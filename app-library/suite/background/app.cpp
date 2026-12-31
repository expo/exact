// C++20 gap stub for `background` (LLP 1279 D1, step 5).
#include "exact_types.hpp"

struct App {
    exact::Task<std::string> scheduleWork() {
        co_return exact::Error::code("E_UNSUPPORTED", "background gap in C++");
    }
    exact::Task<std::string> readWork() {
        co_return exact::Error::code("E_UNSUPPORTED", "background gap in C++");
    }
    exact::Task<std::string> cancelWork() {
        co_return exact::Error::code("E_UNSUPPORTED", "background gap in C++");
    }
    exact::Task<std::string> bgTick() {
        co_return exact::Error::code("E_UNSUPPORTED", "background gap in C++");
    }
};

EXACT_EXPORT(App, scheduleWork, readWork, cancelWork, bgTick);
