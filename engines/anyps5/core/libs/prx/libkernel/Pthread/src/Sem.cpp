#include "prx/libkernel/include/Api.hpp"
#include "../include/Pthread.hpp"
#include "../include/Cancel.hpp"
#include "prx/libc/include/General.hpp"
#include "prx/libkernel/KernelErrors.hpp"
#include "prx/libkernel/Time/include/TimedWait.hpp"
#include <atomic>
#include <cstdint>
#include <memory>
#include <mutex>
#include <optional>
#include <shared_mutex>
#include <stdexcept>
#include <unordered_map>
#include <utility>

namespace {

constexpr int sceBusy = static_cast<int>(0x80020010u);
constexpr int sceTimedOut = static_cast<int>(0x8002003cu);
constexpr int sceSemValueMax = 0x7fffffff;
std::shared_mutex semRegistryMutex;
// Never freed: guest threads may still use semaphores while the process exits.
auto& semRegistry = *new std::unordered_map<PthreadSem, std::shared_ptr<PthreadSemPrivate>>;

PthreadSem destroyedSem() {
    return reinterpret_cast<PthreadSem>(std::uintptr_t{2});
}

std::shared_ptr<PthreadSemPrivate> resolveSem(PthreadSem* sem) {
    if (!sem)
        throw std::invalid_argument("Semaphore pointer is null");
    std::shared_lock lock(semRegistryMutex);
    const auto found = semRegistry.find(std::atomic_ref<PthreadSem>(*sem).load(std::memory_order_acquire));
    if (found == semRegistry.end())
        throw std::runtime_error("Semaphore is not initialized or has been destroyed");
    return found->second;
}

void APS5_VABI releaseSem(void* owner) {
    static_cast<std::shared_ptr<PthreadSemPrivate>*>(owner)->reset();
}

bool takeToken(PthreadSem* sem, std::optional<std::uint64_t> deadlineNanos) {
    ThreadCancel::Check();
    auto owner = resolveSem(sem);
    std::unique_lock lock(owner->_mutex);
    // A canceled thread leaves by longjmp, which skips the destructor of owner.
    CleanupHandler release{};
    void* const mark = ThreadCancel::CleanupMark();
    __pthread_cleanup_push_imp_nid_postfix(releaseSem, &owner, &release);
    ThreadCancel::WaitUntil(owner->_cv, lock, deadlineNanos, [&] { return owner->_count > 0 || owner->_destroyed; });
    ThreadCancel::CleanupRestore(mark);
    if (owner->_count == 0)
        return false;
    --owner->_count;
    return true;
}

}

extern "C" {

int APS5_VABI scePthreadSemInit(PthreadSem* sem, int flag, unsigned int value, const char* name) {
    if (!sem)
        throw std::invalid_argument("Semaphore pointer is null");
    if (value > static_cast<unsigned int>(sceSemValueMax))
        return SCE_KERNEL_ERROR_EINVAL;
    (void)flag;
    (void)name;
    auto replacement = std::make_shared<PthreadSemPrivate>(value);
    const PthreadSem handle = replacement.get();
    std::lock_guard lock(semRegistryMutex);
    semRegistry.emplace(handle, std::move(replacement));
    std::atomic_ref<PthreadSem>(*sem).store(handle, std::memory_order_release);
    return 0;
}

int APS5_VABI scePthreadSemDestroy(PthreadSem* sem) {
    if (!sem)
        throw std::invalid_argument("Semaphore pointer is null");
    std::lock_guard registryLock(semRegistryMutex);
    std::atomic_ref<PthreadSem> slot(*sem);
    const auto found = semRegistry.find(slot.load(std::memory_order_acquire));
    if (found == semRegistry.end())
        throw std::runtime_error("Semaphore is not initialized or has been destroyed");
    const auto owner = std::move(found->second);
    semRegistry.erase(found);
    slot.store(destroyedSem(), std::memory_order_release);
    std::lock_guard lock(owner->_mutex);
    owner->_destroyed = true;
    owner->_cv.NotifyAll();
    return 0;
}

int APS5_VABI scePthreadSemPost(PthreadSem* sem) {
    const auto current = resolveSem(sem);
    std::lock_guard lock(current->_mutex);
    if (current->_destroyed)
        return SCE_KERNEL_ERROR_EINVAL;
    if (current->_count == sceSemValueMax)
        return SCE_KERNEL_ERROR_EOVERFLOW;
    ++current->_count;
    current->_cv.NotifyOne();
    return 0;
}

int APS5_VABI scePthreadSemWait(PthreadSem* sem) {
    return takeToken(sem, std::nullopt) ? 0 : SCE_KERNEL_ERROR_EINVAL;
}

int APS5_VABI scePthreadSemTrywait(PthreadSem* sem) {
    const auto current = resolveSem(sem);
    std::lock_guard lock(current->_mutex);
    if (current->_count <= 0)
        return sceBusy;
    --current->_count;
    return 0;
}

int APS5_VABI scePthreadSemTimedwait(PthreadSem* sem, KernelUseconds usec) {
    return takeToken(sem, TimedWait::DeadlineNanos(usec)) ? 0 : sceTimedOut;
}

int APS5_VABI scePthreadSemGetvalue(PthreadSem* sem, int* value) {
    const auto current = resolveSem(sem);
    if (!value)
        throw std::invalid_argument("Semaphore value pointer is null");
    std::lock_guard lock(current->_mutex);
    *value = current->_count;
    return 0;
}

}
