#pragma once

#include <atomic>
#include <cstdio>
#include <cstdlib>
#include <cstring>

namespace Streaming {

struct SessionSocketChoice {
	const char* path = nullptr;
};

[[nodiscard]] inline SessionSocketChoice SelectSessionSocket(const char* socket,
                                                             const char* protocol) noexcept {
	if (socket == nullptr || *socket == '\0') return {};
	if (protocol != nullptr && std::strcmp(protocol, "2") == 0) return {socket};

	static std::atomic_flag logged = ATOMIC_FLAG_INIT;
	if (!logged.test_and_set(std::memory_order_relaxed))
		std::fprintf(stderr, "Session socket ignored: MSS_SESSION_PROTOCOL must be 2\n");
	return {};
}

[[nodiscard]] inline const char* SessionSocket() noexcept {
	return SelectSessionSocket(std::getenv("MSS_SESSION_SOCKET"),
	                           std::getenv("MSS_SESSION_PROTOCOL")).path;
}

} // namespace Streaming
