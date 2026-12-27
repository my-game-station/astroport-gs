#include "common/hangWatchdog.h"
#include "common/staticOnce.h"
#include "common/logging/log.h"
#include "graphics/host_gpu/graphicContext.h"
#include "graphics/host_gpu/renderer/commandRecorder.h"
#include "graphics/host_gpu/vulkanCommon.h"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cinttypes>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <deque>
#include <mutex>
#include <shared_mutex>
#include <string>
#include <thread>
#include <unordered_map>
#include <vector>

namespace Libs::Graphics {

namespace {

std::atomic_flag g_dumping = ATOMIC_FLAG_INIT;
std::atomic<bool> g_dump_done {false};

} // namespace

static void DumpDeviceFault(GraphicContext& graphics) {
	if (!graphics.device_fault_enabled) {
		return;
	}
	vk::DeviceFaultCountsEXT counts {};
	auto result = graphics.device.getFaultInfoEXT(&counts, nullptr);
	if (result != vk::Result::eSuccess && result != vk::Result::eIncomplete) {
		std::printf("--- Device fault: query failed: %s ---\n", vk::to_string(result).c_str());
		return;
	}
	if (counts.addressInfoCount > 4096 || counts.vendorInfoCount > 4096 || counts.vendorBinarySize > 64u * 1024u * 1024u) {
		std::printf("--- Device fault: driver returned oversized counts; skipping allocation ---\n");
		return;
	}
	std::vector<vk::DeviceFaultAddressInfoEXT> addresses(counts.addressInfoCount);
	std::vector<vk::DeviceFaultVendorInfoEXT>  vendors(counts.vendorInfoCount);
	std::vector<uint8_t>                       binary(static_cast<size_t>(counts.vendorBinarySize));
	vk::DeviceFaultInfoEXT                     info {};
	info.pAddressInfos = addresses.empty() ? nullptr : addresses.data();
	info.pVendorInfos  = vendors.empty() ? nullptr : vendors.data();
	info.pVendorBinaryData = binary.empty() ? nullptr : binary.data();
	result = graphics.device.getFaultInfoEXT(&counts, &info);
	std::printf("--- Device fault (%s): \"%s\" addresses=%u vendor=%u binary=%" PRIu64 " ---\n",
	            vk::to_string(result).c_str(), info.description.data(), counts.addressInfoCount,
	            counts.vendorInfoCount, static_cast<uint64_t>(counts.vendorBinarySize));
	LOGF("--- Device fault (%s): \"%s\" addresses=%u vendor=%u binary=%" PRIu64 " ---\n",
	     vk::to_string(result).c_str(), info.description.data(), counts.addressInfoCount,
	     counts.vendorInfoCount, static_cast<uint64_t>(counts.vendorBinarySize));
	if (!binary.empty()) {
		if (auto* file = std::fopen("_device_fault.nv-gpudmp", "wb"); file != nullptr) {
			std::fwrite(binary.data(), 1, std::min<size_t>(binary.size(), counts.vendorBinarySize), file);
			std::fflush(file);
			std::fclose(file);
			std::printf("  vendor binary written to _device_fault.nv-gpudmp\n");
		}
	}
	for (uint32_t i = 0; i < std::min<size_t>(counts.addressInfoCount, addresses.size()); i++) {
		const auto& address = addresses[i];
		std::printf("  address[%u]: %s at 0x%016" PRIx64 " (precision 0x%" PRIx64 ")\n", i,
		            vk::to_string(address.addressType).c_str(),
		            static_cast<uint64_t>(address.reportedAddress),
		            static_cast<uint64_t>(address.addressPrecision));
		LOGF("  address[%u]: %s at 0x%016" PRIx64 " (precision 0x%" PRIx64 ")\n", i,
		     vk::to_string(address.addressType).c_str(),
		     static_cast<uint64_t>(address.reportedAddress),
		     static_cast<uint64_t>(address.addressPrecision));
	}
	for (uint32_t i = 0; i < std::min<size_t>(counts.vendorInfoCount, vendors.size()); i++) {
		const auto& vendor = vendors[i];
		std::printf("  vendor[%u]: \"%s\" code=0x%016" PRIx64 " data=0x%016" PRIx64 "\n", i,
		            vendor.description.data(), static_cast<uint64_t>(vendor.vendorFaultCode),
		            static_cast<uint64_t>(vendor.vendorFaultData));
		LOGF("  vendor[%u]: \"%s\" code=0x%016" PRIx64 " data=0x%016" PRIx64 "\n", i,
		     vendor.description.data(), static_cast<uint64_t>(vendor.vendorFaultCode),
		     static_cast<uint64_t>(vendor.vendorFaultData));
	}
	std::fflush(stdout);
}

void WaitForDeviceLossDiagnostics(uint32_t start_ms) {
	using Clock = std::chrono::steady_clock;
	const auto start = Clock::now();
	while (!g_dumping.test(std::memory_order_acquire)) {
		if (Clock::now() - start > std::chrono::milliseconds(start_ms)) {
			return; // nobody is reporting
		}
		std::this_thread::sleep_for(std::chrono::milliseconds(5));
	}
	const auto begun = Clock::now();
	while (!g_dump_done.load(std::memory_order_acquire) &&
	       Clock::now() - begun < std::chrono::seconds(10)) {
		std::this_thread::sleep_for(std::chrono::milliseconds(5));
	}
}

void DumpDeviceLossDiagnostics(GraphicContext& graphics, uint64_t tick) {
	HangWatchdog::Scope diagnostics(
	    "device-loss-diagnostics",
	    reinterpret_cast<uint64_t>(static_cast<VkDevice>(graphics.device)), tick);
	if (g_dumping.test_and_set(std::memory_order_acquire)) return;
	// Exiting threads wait for this (WaitForDeviceLossDiagnostics) so the report is complete.
	struct Done {
		~Done() {
			std::fflush(stdout);
			g_dump_done.store(true, std::memory_order_release);
		}
	} done;
	std::printf("--- Device loss: submission/wait tick=%" PRIu64 " ---\n", tick);
	LOGF("--- Device loss: submission/wait tick=%" PRIu64 " ---\n", tick);
	DumpDeviceFault(graphics);
	if (const auto violations = CommandRecorder::GuardViolations(); violations != 0) {
		std::printf("  Kyty command guard (KYTY_CMD_GUARD): %" PRIu64 " violation(s) before the loss\n", violations);
	}
}

namespace {

// Recently destroyed image views (NoteImageViewDestroyed), oldest first; a view created again with
// the same handle leaves the set. Never destroyed: images may still be released during static
// destruction.
struct DeadView {
	uint64_t   guest_address = 0;
	vk::Format format        = vk::Format::eUndefined;
};
struct DeadViews {
	static constexpr size_t                   Limit = 1u << 16u;
	std::shared_mutex                         mutex;
	std::unordered_map<VkImageView, DeadView> views;
	std::deque<VkImageView>                   order;
};
DeadViews& GetDeadViews() {
	static auto* registry = new DeadViews;
	return *registry;
}
std::atomic<bool> g_any_dead_views {false};

void ReportDeadView(const char* where, const char* what, uint32_t index, VkImageView view) {
	static std::atomic<uint32_t> reported {0};
	const auto                   count = reported.fetch_add(1, std::memory_order_relaxed) + 1u;
	if (count > 32 && (count & (count - 1u)) != 0) {
		return;
	}
	DeadView dead {};
	{
		auto&            registry = GetDeadViews();
		std::shared_lock lock(registry.mutex);
		if (const auto found = registry.views.find(view); found != registry.views.end()) {
			dead = found->second;
		}
	}
	LOGF("DEAD image view in %s: %s %u, view %p of guest 0x%016" PRIx64
	     " format %d; replaced with a null view (%u so far)\n",
	     where, what, index, static_cast<void*>(view), dead.guest_address,
	     static_cast<int>(dead.format), count);
}

} // namespace

bool DeadViewScrubEnabled() {
	static constexpr auto enabled_init = [] {
		const char* value = std::getenv("KYTY_DEAD_VIEW_SCRUB");
		return value != nullptr && std::strcmp(value, "0") != 0;
	};
	static constinit Common::StaticOnce<std::remove_cvref_t<decltype(enabled_init())>> enabled_once;
	const bool& enabled = enabled_once.Get(enabled_init);
	return enabled;
}

void NoteImageViewCreated(vk::ImageView view) {
	if (view == nullptr || !g_any_dead_views.load(std::memory_order_relaxed)) {
		return;
	}
	auto&            registry = GetDeadViews();
	std::unique_lock lock(registry.mutex);
	registry.views.erase(static_cast<VkImageView>(view));
}

void NoteImageViewDestroyed(vk::ImageView view, uint64_t guest_address, vk::Format format) {
	if (view == nullptr) {
		return;
	}
	const auto       key      = static_cast<VkImageView>(view);
	auto&            registry = GetDeadViews();
	std::unique_lock lock(registry.mutex);
	const auto [entry, inserted] =
	    registry.views.insert_or_assign(key, DeadView {guest_address, format});
	if (inserted) {
		registry.order.push_back(key);
	}
	while (registry.order.size() > DeadViews::Limit) {
		registry.views.erase(registry.order.front());
		registry.order.pop_front();
	}
	g_any_dead_views.store(true, std::memory_order_relaxed);
}

bool DiagnosticViewIsLive(vk::ImageView view) {
	if (view == nullptr || !g_any_dead_views.load(std::memory_order_relaxed)) {
		return true;
	}
	auto&            registry = GetDeadViews();
	std::shared_lock lock(registry.mutex);
	return !registry.views.contains(static_cast<VkImageView>(view));
}

void ScrubDeadRenderingViews(const vk::RenderingInfo& info, const char* where) {
	if (!g_any_dead_views.load(std::memory_order_relaxed)) {
		return;
	}
	const auto clear = [](const vk::RenderingAttachmentInfo* attachment) {
		auto* writable             = const_cast<vk::RenderingAttachmentInfo*>(attachment);
		writable->imageView        = nullptr;
		writable->resolveImageView = nullptr;
		writable->resolveMode      = vk::ResolveModeFlagBits::eNone;
	};
	const auto scrub = [&](const vk::RenderingAttachmentInfo* attachment, const char* what,
	                       uint32_t index) {
		if (attachment == nullptr || DiagnosticViewIsLive(attachment->imageView)) {
			return;
		}
		ReportDeadView(where, what, index, attachment->imageView);
		clear(attachment);
	};
	for (uint32_t i = 0; i < info.colorAttachmentCount && info.pColorAttachments != nullptr; i++) {
		scrub(info.pColorAttachments + i, "color attachment", i);
	}
	const auto depth_view =
	    info.pDepthAttachment != nullptr ? info.pDepthAttachment->imageView : vk::ImageView {};
	scrub(info.pDepthAttachment, "depth attachment", 0);
	if (info.pStencilAttachment != nullptr && depth_view &&
	    info.pStencilAttachment->imageView == depth_view && !DiagnosticViewIsLive(depth_view)) {
		clear(info.pStencilAttachment); // the depth attachment's view, reported with it
	} else {
		scrub(info.pStencilAttachment, "stencil attachment", 0);
	}
}

void ScrubDeadDescriptorViews(const vk::WriteDescriptorSet* writes, uint32_t count,
                              const char* where) {
	if (!g_any_dead_views.load(std::memory_order_relaxed) || writes == nullptr) {
		return;
	}
	for (uint32_t i = 0; i < count; i++) {
		const auto& write = writes[i];
		// Storage images only: a write through a stale view faults, a read through one samples
		// garbage (and checking every sampled image costs a lookup per texture per draw).
		if (write.pImageInfo == nullptr ||
		    write.descriptorType != vk::DescriptorType::eStorageImage) {
			continue;
		}
		for (uint32_t k = 0; k < write.descriptorCount; k++) {
			const auto& info = write.pImageInfo[k];
			if (DiagnosticViewIsLive(info.imageView)) {
				continue;
			}
			ReportDeadView(where, "descriptor binding", write.dstBinding, info.imageView);
			const_cast<vk::DescriptorImageInfo&>(info).imageView = nullptr;
		}
	}
}

} // namespace Libs::Graphics
