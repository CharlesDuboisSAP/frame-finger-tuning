#include "frame-touch-telemetry.hpp"
#include <cassert>
int main(){
    const std::string packet="FRAME_TOUCH_1 100 1000 900 0 0 -1 -1 200 150 700 0 82 10 90 0 0 500";
    auto found=frame_touch::parse(packet,101);
    assert(found[0].raw==1000 && found[0].cutoff==900);
    assert(found[2].raw==-1 && found[7].cutoff==500);
    assert(frame_touch::parse(packet,102)[0].raw==-1);
    assert(frame_touch::parse(packet+" 0",101)[0].raw==-1);
    assert(frame_touch::parse("FRAME_TOUCH_1 100 1001 0",101)[0].raw==-1);
}
