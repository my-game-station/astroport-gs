#ifndef EMULATOR_SRC_GRAPHICS_HOST_GPU_RENDERER_PIPELINE_EMPTYFRAGMENT_H_
#define EMULATOR_SRC_GRAPHICS_HOST_GPU_RENDERER_PIPELINE_EMPTYFRAGMENT_H_

#include "graphics/host_gpu/vulkanCommon.h"

#include <array>
#include <cstdint>

namespace Libs::Graphics::EmptyFragment {

// KYTY_EMPTY_FS (default 0 = off; idea from chenxiao07/KytyPS5 5a7fa9a1b): a graphics pipeline the
// guest gives no pixel shader gets an empty fragment shader (no inputs, no outputs, early fragment
// tests). NVIDIA drains the pipe between consecutive draws whose pipelines differ in having a
// fragment stage (a depth-only draw beside a shaded one in the same pass); with the empty stage
// every pipeline has one. It changes no output: color outputs of a fragment shader that writes none
// are as undefined as without a fragment shader, and the depth/stencil work stays ahead of its
// invocations as without one.
//   1: on when the device is NVIDIA; 2: on for every vendor (tests).
// Applied to a copy of the create info at the driver call only (Apply), after every content key
// (pipeline journal, known keys, pipeline list snapshots) was taken from the
// original: no stored key or list entry depends on the switch or the device, and toggling it only
// makes the affected pipelines miss the driver's pipeline cache once.

// Once, on the device-owning thread, before any graphics pipeline is created.
void Configure(vk::Device device, uint32_t vendor_id);
// The empty module, or null when the switch is off for this device.
[[nodiscard]] vk::ShaderModule Module() noexcept;
// Pure decision (tests): whether a pipeline with these properties gets the empty stage.
[[nodiscard]] bool Eligible(bool library, bool linked, uint32_t stage_count, bool has_fragment,
                            bool rasterizer_discard) noexcept;

struct Storage {
	vk::GraphicsPipelineCreateInfo                 info {};
	std::array<vk::PipelineShaderStageCreateInfo, 8> stages {};
};
// `info`, or a copy of it in `storage` with the empty fragment stage appended when Module() is set
// and the pipeline is eligible (monolithic, has stages, no fragment stage, rasterization on).
[[nodiscard]] const vk::GraphicsPipelineCreateInfo& Apply(const vk::GraphicsPipelineCreateInfo& info,
                                                          Storage& storage) noexcept;
// vkCreateGraphicsPipelines for one pipeline, with the empty stage applied.
[[nodiscard]] vk::Result CreateGraphics(vk::Device device, vk::PipelineCache cache,
                                        const vk::GraphicsPipelineCreateInfo& info, vk::Pipeline* pipeline);
// Pipelines created with the empty stage so far.
[[nodiscard]] uint64_t AppliedCount() noexcept;
// Tests: use `module` (an opaque handle, nothing is created) as the empty module; null turns it off.
void SetModuleForTest(vk::ShaderModule module) noexcept;

} // namespace Libs::Graphics::EmptyFragment

#endif // EMULATOR_SRC_GRAPHICS_HOST_GPU_RENDERER_PIPELINE_EMPTYFRAGMENT_H_
