#ifndef CORE_LIBS_PRX_LIBSCEFREETYPEOT_INCLUDE_API_HPP
#define CORE_LIBS_PRX_LIBSCEFREETYPEOT_INCLUDE_API_HPP

#include "prx/libc/include/general/VabiMacros.hpp"

#include <cstdint>

namespace FreeType {

struct GuestVector {
    std::int64_t x;
    std::int64_t y;
};

struct GuestOutline {
    std::uint16_t n_contours;
    std::uint16_t n_points;
    GuestVector* points;
    unsigned char* tags;
    std::uint16_t* contours;
    std::int32_t flags;
};

}

extern "C" {

std::int32_t APS5_VABI FT_Outline_GetInsideBorder_nid_postfix(const FreeType::GuestOutline* outline);
std::int32_t APS5_VABI FT_Outline_GetOutsideBorder_nid_postfix(const FreeType::GuestOutline* outline);
int APS5_VABI ft_corner_is_flat_nid_postfix(std::int64_t in_x, std::int64_t in_y, std::int64_t out_x, std::int64_t out_y);
int APS5_VABI ft_corner_orientation_nid_postfix(std::int64_t in_x, std::int64_t in_y, std::int64_t out_x, std::int64_t out_y);

}

#endif
