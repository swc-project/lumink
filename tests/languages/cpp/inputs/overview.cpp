#include <string_view>

namespace archive {
// Member paths can use either separator, regardless of the host OS.
[[nodiscard]]
constexpr auto filename(std::string_view path) noexcept {
    const auto pos = path.find_last_of(R"(/\)");
    return pos == std::string_view::npos ? path : path.substr(pos + 1);
}

auto title(std::string_view path) -> std::string_view {
    const auto name = filename(path);
    return name.substr(0, name.rfind('.'));
}

template<typename Emit>
void visit(std::string_view path, Emit emit) {
    if (const auto name = filename(path); !name.empty())
        emit(name);
}

static_assert(filename(R"(tracks\été.wav)") == "été.wav");
static_assert(filename(R"path(mix/take (2).wav)path") == "take (2).wav");
}
