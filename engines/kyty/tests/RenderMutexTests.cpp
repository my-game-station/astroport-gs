// The renderer lock (RenderMutex, graphics/host_gpu/renderer/renderContext.h) keeps its owner and a requester
// out of each other's section, with KYTY_RENDER_LOCK_ASYMMETRIC off and on. No Vulkan device.
// Prints the owner's cost per acquisition for both.

#include "common/handoffLean.h"
#include "graphics/host_gpu/renderer/renderContext.h"

#include <atomic>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <thread>

using Libs::Graphics::RenderLockGuard;
using Libs::Graphics::RenderMutex;

namespace {

constexpr uint64_t OwnerLocks = 5'000'000;

bool Run(const char* asymmetric) {
#if defined(_WIN32)
	_putenv_s("KYTY_RENDER_LOCK_ASYMMETRIC", asymmetric);
#else
	setenv("KYTY_RENDER_LOCK_ASYMMETRIC", asymmetric, 1);
#endif
	RenderMutex mutex;
	uint64_t    count    = 0; // not atomic: the lock is what protects it
	uint64_t    requests = 0;
	double      alone_ns = 0;

	std::atomic<bool> contended {false};
	std::atomic<bool> done {false};
	std::thread       owner([&] {
		mutex.BecomeOwner();
		const auto start = std::chrono::steady_clock::now();
		for (uint64_t i = 0; i < OwnerLocks; i++) {
			RenderLockGuard lock(mutex);
			++count;
		}
		alone_ns = std::chrono::duration<double, std::nano>(std::chrono::steady_clock::now() - start).count();
		contended = true;
		for (uint64_t i = 0; i < OwnerLocks; i++) {
			RenderLockGuard lock(mutex);
			++count;
		}
		mutex.ResignOwner();
		done = true;
	});
	while (!contended) {
		std::this_thread::yield();
	}
	while (!done) {
		{
			RenderLockGuard lock(mutex);
			++count;
			++requests;
		}
		std::this_thread::sleep_for(std::chrono::microseconds(20)); // requests are rare in the renderer too
	}
	owner.join();
	std::printf("render lock, asymmetric %s: %.1f ns per owner acquisition, %llu requests\n", asymmetric,
	            alone_ns / static_cast<double>(OwnerLocks), static_cast<unsigned long long>(requests));
	if (requests == 0) {
		std::printf("RenderMutexTests: failed: no request while the owner was running\n");
		return false;
	}
	if (count != 2 * OwnerLocks + requests) {
		std::printf("RenderMutexTests: failed: the owner and a requester were inside together\n");
		return false;
	}
	return true;
}

} // namespace

int main() {
	if (!Run("0")) {
		return 1;
	}
	if (!Common::HandoffLean::StoreFlushAvailable()) {
		std::printf("asymmetric render lock: skipped: no process-wide store flush on this system\n");
	} else if (!Run("1")) {
		return 1;
	}
	std::printf("render mutex tests passed\n");
	return 0;
}
