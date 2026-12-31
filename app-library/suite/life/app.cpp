// C++20 gap stub for `life` (LLP 1279 D1, step 5).
#include "exact_types.hpp"

struct App {
    exact::Task<std::string> lifeStatus() {
        co_return exact::Error::code("E_UNSUPPORTED", "life gap in C++");
    }
    exact::Task<std::string> probeBgTask() {
        co_return exact::Error::code("E_UNSUPPORTED", "life gap in C++");
    }
};

EXACT_EXPORT(App, lifeStatus, probeBgTask);
