// C++20 gap stub for `files` (LLP 1279 D1, step 5).
#include "exact_types.hpp"

struct App {
    exact::Task<std::string> fileOp(std::string /*op*/) {
        co_return exact::Error::code("E_UNSUPPORTED", "files gap in C++");
    }
};

EXACT_EXPORT(App, fileOp);
