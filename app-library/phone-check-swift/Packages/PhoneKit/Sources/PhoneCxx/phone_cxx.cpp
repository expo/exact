#include "phone_cxx.h"
#include <vector>
extern "C" int phone_cxx_sum(void) { std::vector<int> v = {600, 11}; return v[0] + v[1]; }
