#include "prx/libkernel/Semaphore/include/Semaphore.hpp"
#include "prx/libkernel/include/Api.hpp"
#include "prx/libkernel/Time/include/Time.hpp"
#include "prx/libc/include/General.hpp"
#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstdlib>

#include <stdexcept>
#include <string>
#include <utility>

KernelSemaPrivate::KernelSemaPrivate(std::int32_t initCount, std::int32_t maxCount, std::string name, bool isPriorityOrder)
 : name(std::move(name)), tokenCount(initCount), initCount(initCount), maxCount(maxCount), isPriorityOrder(isPriorityOrder) {
}

static bool TraceSync() {
 static const bool enabled = std::getenv("APS5_TRACE_SYNC") != nullptr;
 return enabled;
}

extern "C" {

int APS5_VABI sceKernelCreateSema(KernelSema* sem, const char* name, uint32_t attr, int init, int max, void* opt) {
 (void)opt;
 if (sem == nullptr) {
  APS5_INVALID_ARG_EX;
 }
 if ((attr & ~0x103u) != 0 || (attr & 3u) == 3u || name == nullptr || init < 0 || max <= 0 || init > max) {
  return SCE_KERNEL_ERROR_EINVAL;
 }
 if ((attr & 0x100u) != 0) {
  NotImplemented_nid_no_patch("sceKernelCreateSema with attribute bit 0x100");
 }

 *sem = new KernelSemaPrivate(init, max, std::string(name), attr == 2);
 if (TraceSync()) std::fprintf(stderr, "[sema] create %p '%s' attr=0x%x init=%d max=%d\n", static_cast<void*>(*sem), name, attr, init, max);
 return KERNEL_SEMA_OK;
}

int APS5_VABI sceKernelPollSema(KernelSema sem, int need) {
 if (sem == nullptr) {
  return SCE_KERNEL_ERROR_ESRCH;
 }
 if (need <= 0 || need > sem->maxCount) {
  return SCE_KERNEL_ERROR_EINVAL;
 }

 std::lock_guard<std::mutex> lock(sem->mutex);
 if (sem->tokenCount < need) {
  return SCE_KERNEL_ERROR_EBUSY;
 }
 sem->tokenCount -= need;
 return KERNEL_SEMA_OK;
}

int APS5_VABI sceKernelSignalSema(KernelSema sem, int count) {
 if (sem == nullptr) {
  return SCE_KERNEL_ERROR_ESRCH;
 }
 if (count <= 0) {
  return SCE_KERNEL_ERROR_EINVAL;
 }

 std::lock_guard<std::mutex> lock(sem->mutex);
 if (count > sem->maxCount - sem->tokenCount) {
  return SCE_KERNEL_ERROR_EINVAL;
 }
 const auto before = sem->tokenCount;
 sem->tokenCount += count;
 if (TraceSync()) std::fprintf(stderr, "[sema] signal %p '%s' count=%d have=%d->%d\n", static_cast<void*>(sem), sem->name.c_str(), count, before, sem->tokenCount);
 // The first waiter that needs more than is left blocks the ones behind it, as on the console.
 while (!sem->queue.empty() && sem->queue.front()->need <= sem->tokenCount) {
  KernelSemaWaiter* const waiter = sem->queue.front();
  sem->queue.pop_front();
  sem->tokenCount -= waiter->need;
  waiter->granted = true;
  waiter->wake.NotifyOne();
 }
 return KERNEL_SEMA_OK;
}

int APS5_VABI sceKernelWaitSema(KernelSema sem, int need, KernelUseconds* time) {
 if (sem == nullptr) {
  return SCE_KERNEL_ERROR_ESRCH;
 }
 if (need <= 0) {
  APS5_INVALID_ARG_EX;
 }
 if (need > sem->maxCount) {
  return SCE_KERNEL_ERROR_EINVAL;
 }

 std::unique_lock<std::mutex> lock(sem->mutex);
 const std::uint64_t generation = sem->cancelGeneration;
 KernelSemaWaiter waiter{need};
 const int available = sem->tokenCount;
 if (!sem->deleted && available >= need) {
  sem->tokenCount -= need;
  waiter.granted = true;
 } else {
  auto position = sem->queue.end();
  if (sem->isPriorityOrder && scePthreadGetprio(scePthreadSelf(), &waiter.priority) == KERNEL_SEMA_OK) {
   position = std::find_if(sem->queue.begin(), sem->queue.end(), [&](const KernelSemaWaiter* queued) { return queued->priority > waiter.priority; });
  }
  sem->queue.insert(position, &waiter);
 }
 ++sem->waiterCount;
 struct WaiterGuard {
  KernelSemaPrivate* sem;
  KernelSemaWaiter* waiter;
  ~WaiterGuard() {
   --sem->waiterCount;
   if (!waiter->granted) sem->queue.remove(waiter);
   if (sem->deleted) sem->condition.NotifyAll();
  }
 } waiterGuard{sem, &waiter};

 const auto waitStart = std::chrono::steady_clock::now();
 const void* caller = __builtin_return_address(0);
 if (TraceSync()) std::fprintf(stderr, "[sema] wait begin %p '%s' need=%d have=%d timeout=%lld caller=%p\n", static_cast<void*>(sem), sem->name.c_str(), need, available, time ? static_cast<long long>(*time) : -1LL, caller);
 const auto traceSyncWaitEnd = [&](int result) {
  if (TraceSync()) std::fprintf(stderr, "[sema] wait end %p '%s' result=0x%x have=%d caller=%p\n", static_cast<void*>(sem), sem->name.c_str(), result, sem->tokenCount, caller);
 };
 const auto traceWait = [&](bool timedOut) {
  KernelTraceWait_nid_postfix("sema", caller, static_cast<std::uint64_t>(std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now() - waitStart).count()), timedOut);
 };
 const auto released = [&] { return waiter.granted || sem->deleted || sem->cancelGeneration != generation; };
 bool timedOut = false;
 if (time == nullptr) {
  waiter.wake.Wait(lock, released);
 } else {
  const std::uint64_t deadline = TimedWait::DeadlineNanos(*time);
  timedOut = !waiter.wake.WaitUntil(lock, deadline, released);
  *time = static_cast<KernelUseconds>(TimedWait::RemainingMicros(deadline));
 }
 traceWait(timedOut);
 int result = SCE_KERNEL_ERROR_ETIMEDOUT;
 if (waiter.granted) {
  result = KERNEL_SEMA_OK;
 } else if (sem->deleted) {
  result = SCE_KERNEL_ERROR_EACCES;
 } else if (sem->cancelGeneration != generation) {
  result = SCE_KERNEL_ERROR_ECANCELED;
 }
 traceSyncWaitEnd(result);
 return result;
}

int APS5_VABI sceKernelCancelSema(KernelSema sem, int count, int* threads) {
 if (sem == nullptr) {
  return SCE_KERNEL_ERROR_ESRCH;
 }

 std::lock_guard<std::mutex> lock(sem->mutex);
 if (count > sem->maxCount) {
  return SCE_KERNEL_ERROR_EINVAL;
 }
 if (threads != nullptr) {
  *threads = static_cast<int>(sem->queue.size());
 }
 sem->tokenCount = count < 0 ? sem->initCount : count;
 ++sem->cancelGeneration;
 for (KernelSemaWaiter* waiter : sem->queue) waiter->wake.NotifyOne();
 sem->queue.clear();
 return KERNEL_SEMA_OK;
}

int APS5_VABI sceKernelDeleteSema(KernelSema sem) {
 if (sem == nullptr) {
  return SCE_KERNEL_ERROR_ESRCH;
 }

 std::unique_lock<std::mutex> lock(sem->mutex);
 sem->deleted = true;
 for (KernelSemaWaiter* waiter : sem->queue) waiter->wake.NotifyOne();
 sem->condition.Wait(lock, [&] { return sem->waiterCount == 0; });
 lock.unlock();
 delete sem;
 return KERNEL_SEMA_OK;
}

}
