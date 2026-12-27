#ifndef EMULATOR_SRC_GRAPHICS_HOST_GPU_RENDERER_PIPELINE_PIPELINESNAPSHOT_H_
#define EMULATOR_SRC_GRAPHICS_HOST_GPU_RENDERER_PIPELINE_PIPELINESNAPSHOT_H_

#include "graphics/host_gpu/vulkanCommon.h"

#include <cstdint>
#include <functional>
#include <memory>
#include <span>
#include <string>
#include <vector>

namespace Libs::Graphics {

// Deep copy of a monolithic graphics pipeline create info, restricted to the structures the
// renderer uses (pipeline/shaders.cpp). The copy owns everything it points to and does not move.
class GraphicsPipelineSnapshot {
public:
	// Null when `info` uses anything the copy does not reproduce exactly. allow_mesh also copies
	// mesh-shader pipelines (no vertex input; stages may require their subgroup size).
	[[nodiscard]] static std::unique_ptr<GraphicsPipelineSnapshot>
	Capture(const vk::GraphicsPipelineCreateInfo& info, bool allow_mesh = false);

	GraphicsPipelineSnapshot(const GraphicsPipelineSnapshot&)            = delete;
	GraphicsPipelineSnapshot& operator=(const GraphicsPipelineSnapshot&) = delete;

	// The monolithic create info, pointing into this object.
	[[nodiscard]] const vk::GraphicsPipelineCreateInfo& Info() const { return m_create; }

	// Every field of the create info as words, with each shader module replaced by `module_hash`
	// of it and without the layout (KYTY_PIPELINE_KNOWN and KYTY_PIPELINE_JOURNAL key pipelines by
	// this plus the layout signature). False when a module has no hash (0).
	using ModuleHashFn = std::function<uint64_t(vk::ShaderModule)>;
	[[nodiscard]] bool Serialize(std::vector<uint32_t>& out, const ModuleHashFn& module_hash) const;
	// The snapshot Serialize wrote, with the modules `module_for` gives for the hashes and `layout`.
	// Null when the words are malformed or a module is missing (null).
	using ModuleLookupFn = std::function<vk::ShaderModule(uint64_t)>;
	[[nodiscard]] static std::unique_ptr<GraphicsPipelineSnapshot>
	Deserialize(std::span<const uint32_t> words, const ModuleLookupFn& module_for, vk::PipelineLayout layout);
	// The module hashes Serialize wrote (vertex first), without looking modules up.
	[[nodiscard]] static std::vector<uint64_t> SerializedModules(std::span<const uint32_t> words);

private:
	GraphicsPipelineSnapshot() = default;
	void Wire();

	vk::GraphicsPipelineCreateInfo                             m_create {};
	vk::PipelineRenderingCreateInfo                            m_rendering {};
	std::vector<vk::Format>                                    m_color_formats;
	std::vector<vk::PipelineShaderStageCreateInfo>             m_stages;
	std::vector<std::string>                                   m_stage_names;
	std::vector<vk::PipelineShaderStageRequiredSubgroupSizeCreateInfo> m_stage_subgroups; // 0: none
	bool                                                       m_mesh = false;
	vk::PipelineVertexInputStateCreateInfo                     m_vertex_input {};
	std::vector<vk::VertexInputBindingDescription>             m_bindings;
	std::vector<vk::VertexInputAttributeDescription>           m_attributes;
	vk::PipelineInputAssemblyStateCreateInfo                   m_input_assembly {};
	vk::PipelineViewportStateCreateInfo                        m_viewport {};
	bool                                                       m_has_depth_clip_control = false;
	vk::PipelineViewportDepthClipControlCreateInfoEXT          m_depth_clip_control {};
	vk::PipelineRasterizationStateCreateInfo                   m_rasterization {};
	bool                                                       m_has_depth_clip = false;
	vk::PipelineRasterizationDepthClipStateCreateInfoEXT       m_depth_clip {};
	bool                                                       m_has_provoking_vertex = false;
	vk::PipelineRasterizationProvokingVertexStateCreateInfoEXT m_provoking_vertex {};
	vk::PipelineMultisampleStateCreateInfo                     m_multisample {};
	// NV mixed samples (KYTY_EQAA_MIXED): the coverage reduction mode and the attachments' sample
	// counts. Serialized as an optional block, so pipelines that use them keep a journal key.
	bool                                                       m_has_reduction = false;
	vk::PipelineCoverageReductionStateCreateInfoNV             m_reduction {};
	bool                                                       m_has_sample_count = false;
	vk::AttachmentSampleCountInfoAMD                           m_sample_count {};
	std::vector<vk::SampleCountFlagBits>                       m_color_samples;
	// Per stage: specialization constants (journal keys only); empty map = none.
	struct Specialization {
		std::vector<vk::SpecializationMapEntry> entries;
		std::vector<uint8_t>                    data;
		vk::SpecializationInfo                  info {};
	};
	std::vector<Specialization>                                m_specializations;
	bool                                                       m_has_specialization = false;
	bool                                                       m_has_depth_stencil = false;
	vk::PipelineDepthStencilStateCreateInfo                    m_depth_stencil {};
	vk::PipelineColorBlendStateCreateInfo                      m_color_blend {};
	std::vector<vk::PipelineColorBlendAttachmentState>         m_blend_attachments;
	bool                                                       m_has_color_write = false;
	vk::PipelineColorWriteCreateInfoEXT                        m_color_write {};
	std::vector<vk::Bool32>                                    m_color_write_enables;
	vk::PipelineDynamicStateCreateInfo                         m_dynamic {};
	std::vector<vk::DynamicState>                              m_dynamic_states;
	vk::ShaderModule                                           m_vertex_module   = nullptr;
	vk::ShaderModule                                           m_fragment_module = nullptr;
	// Tessellation (Capture with allow_mesh): the patch size and which extra stages are present.
	bool                                                       m_tessellation    = false;
	vk::PipelineTessellationStateCreateInfo                    m_tess_state {};
	uint32_t                                                   m_tess_stages     = 0; // ShaderStageFlags seen
	bool AddTessellationStage(vk::ShaderStageFlagBits stage) {
		const auto bit = static_cast<uint32_t>(stage);
		if ((stage != vk::ShaderStageFlagBits::eTessellationControl &&
		     stage != vk::ShaderStageFlagBits::eTessellationEvaluation && stage != vk::ShaderStageFlagBits::eGeometry) ||
		    (m_tess_stages & bit) != 0) {
			return false;
		}
		m_tess_stages |= bit;
		return true;
	}
};

} // namespace Libs::Graphics

#endif // EMULATOR_SRC_GRAPHICS_HOST_GPU_RENDERER_PIPELINE_PIPELINESNAPSHOT_H_
