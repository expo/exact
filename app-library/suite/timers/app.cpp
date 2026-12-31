// C++20 gap stub for `timers` (LLP 1279 D1, step 5).
#include "exact_types.hpp"

struct App {
    exact::Task<std::string> waitFor(double /*ms*/) {
        co_return exact::Error::code("E_UNSUPPORTED", "timers gap in C++");
    }
    exact::Task<std::string> raceTimeout() {
        co_return exact::Error::code("E_UNSUPPORTED", "timers gap in C++");
    }
    exact::Task<std::string> checkClock() {
        co_return exact::Error::code("E_UNSUPPORTED", "timers gap in C++");
    }
};

EXACT_EXPORT(App, waitFor, raceTimeout, checkClock);
