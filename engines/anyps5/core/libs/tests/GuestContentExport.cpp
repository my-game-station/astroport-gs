#include "prx/libSceContentExport/include/Api.hpp"
#include "SceTypes.hpp"
#include <cstdint>
#include <cstdlib>
#include <set>
#include <stdexcept>

namespace {

void Require(bool value) { if (!value) std::abort(); }

template <typename TException = std::logic_error, typename TAction>
bool Throws(TAction action) {
    try {
        action();
    } catch (const TException&) {
        return true;
    }
    return false;
}

constexpr int Canceled = static_cast<int>(0x809D3001u);
constexpr int NotInitialized = static_cast<int>(0x809D3004u);
constexpr int InvalidArgument = static_cast<int>(0x809D3016u);
int allocator = 0;

std::int32_t APS5_VABI UnexpectedCallback(const void**, std::size_t*, void*) { std::abort(); }

void RequireExports(std::int32_t expId, int expected) {
    const ContentExportParam param{};
    const ContentExportSfParam sfParam{};
    const ContentExportCallbackParam data{};
    char path[8];
    const auto check = [&](int result) {
        Require(result == expected);
        Require(path[0] == (expected == Canceled ? '\0' : 'x') && path[1] == 'x');
        path[0] = 'x';
    };
    path[0] = path[1] = 'x';
    check(sceContentExportFromData(expId, &param, 4, UnexpectedCallback, nullptr, path, sizeof(path)));
    check(sceContentExportFromDataWithThumbnail(expId, &param, &data, "image/jpeg", &data, path, sizeof(path)));
    check(sceContentExportFromFile(expId, &param, "/temp0/a.png", path, sizeof(path)));
    check(sceContentExportFromFileWithThumbnail(expId, &param, "/temp0/a.png", "/temp0/b.jpg", path, sizeof(path)));
    check(sceContentExportFromFileForSf(expId, &param, &sfParam, "/temp0/a.png", nullptr, path, sizeof(path)));
    check(sceContentExportFromFileWithContentIdList(expId, &param, "/temp0/a.png", nullptr, nullptr, 0, path, sizeof(path)));
    check(sceContentExportFromFileWithTitleIdList(expId, &param, "/temp0/a.png", nullptr, "PPSA00000", path, sizeof(path)));
}

void RequireExportArguments(std::int32_t expId) {
    const ContentExportParam param{};
    char path[2]{'x', 'x'};
    Require(sceContentExportFromData(expId, nullptr, 4, UnexpectedCallback, nullptr, path, sizeof(path)) == InvalidArgument);
    Require(sceContentExportFromData(expId, &param, 4, nullptr, nullptr, path, sizeof(path)) == InvalidArgument);
    Require(sceContentExportFromFile(expId, &param, nullptr, path, sizeof(path)) == InvalidArgument);
    Require(sceContentExportFromFileWithThumbnail(expId, &param, "/temp0/a.png", nullptr, path, sizeof(path)) == InvalidArgument);
    Require(sceContentExportFromFileWithContentIdList(expId, &param, "/temp0/a.png", nullptr, nullptr, 1, path, sizeof(path)) == InvalidArgument);
    Require(sceContentExportFromData(expId, &param, 4, UnexpectedCallback, nullptr, nullptr, 0) == Canceled);
    Require(sceContentExportFromData(expId, &param, 4, UnexpectedCallback, nullptr, path, 0) == Canceled);
    Require(path[0] == 'x');
}

}

int main() {
    RequireExports(0, NotInitialized);
    ContentExportInitParam2 param{&allocator, &allocator, nullptr, 0x10000, 0, 0};
    Require(Throws([] { sceContentExportInit2(nullptr); }));
    Require(sceContentExportTerm() == static_cast<int>(0x809D3004u));
    Require(sceContentExportStart() == static_cast<int>(0x809D3004u));
    Require(Throws([] { sceContentExportFinish(1); }));
    ContentExportInitParam2 missing = param;
    missing.free_func = nullptr;
    Require(Throws([&] { sceContentExportInit2(&missing); }));
    ContentExportInitParam2 reserved = param;
    reserved.reserved1 = 1;
    Require(Throws([&] { sceContentExportInit2(&reserved); }));
    Require(sceContentExportInit2(&param) == 0);
    Require(Throws([&] { sceContentExportInit2(&param); }));
    Require(sceContentExportTerm() == 0);
    Require(sceContentExportTerm() == static_cast<int>(0x809D3004u));
    Require(sceContentExportInit2(&param) == 0);

    std::set<int> sessions;
    for (int i = 0; i < 10; ++i) {
        int session = sceContentExportStart();
        Require(session == i);
        Require(sessions.insert(session).second);
    }
    Require(sceContentExportStart() == static_cast<int>(0x809D3018u));
    Require(sceContentExportTerm() == static_cast<int>(0x809D3003u));
    int first = *sessions.begin();
    RequireExports(first, Canceled);
    RequireExportArguments(first);
    Require(sceContentExportCancel(first) == static_cast<int>(0x809D3002u));
    Require(sceContentExportFinish(first) == 0);
    Require(Throws<std::invalid_argument>([&] { sceContentExportFinish(first); }));
    Require(Throws<std::invalid_argument>([&] { sceContentExportGetProgress(first); }));
    Require(Throws<std::invalid_argument>([&] { sceContentExportCancel(first); }));
    RequireExports(first, InvalidArgument);
    Require(Throws<std::invalid_argument>([] { sceContentExportFinish(0); }));
    Require(Throws<std::invalid_argument>([] { sceContentExportFinish(-1); }));
    sessions.erase(first);
    int reopened = sceContentExportStart();
    Require(reopened == first);
    Require(sessions.insert(reopened).second);
    Require(sceContentExportStart() == static_cast<int>(0x809D3018u));
    Require(sceContentExportFinish(7) == 0);
    Require(sceContentExportFinish(3) == 0);
    Require(sceContentExportStart() == 3);
    Require(sceContentExportStart() == 7);
    for (int session : sessions) Require(sceContentExportFinish(session) == 0);
    Require(sceContentExportTerm() == 0);
    Require(sceContentExportStart() == static_cast<int>(0x809D3004u));
    Require(Throws([&] { sceContentExportFinish(reopened); }));
    Require(Throws<std::runtime_error>([] { sceContentExportAddToFavorites(0); }));
    Require(Throws<std::runtime_error>([] { sceContentExportDataProvideFunction(); }));
    Require(Throws<std::runtime_error>([] { sceContentExportFree(); }));
    Require(Throws<std::runtime_error>([] { sceContentExportFrom(); }));
    Require(Throws<std::runtime_error>([] { sceContentExportInit(nullptr); }));
    Require(Throws<std::runtime_error>([] { sceContentExportMalloc(); }));
    Require(Throws<std::runtime_error>([] { sceContentExportRemoveFromFavorites(0); }));
    Require(Throws<std::runtime_error>([] { sceContentExportRenameContent(0, nullptr); }));
    Require(Throws<std::runtime_error>([] { sceContentExportValidateContents(nullptr, 0); }));
}

