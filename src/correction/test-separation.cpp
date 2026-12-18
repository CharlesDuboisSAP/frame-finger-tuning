#include "finger-separation.hpp"
#include <cassert>
int main(){
    using namespace separation;
    Sample s{};s[48]=10;s[49]=900;s[50]=50;s[51]=850;
    s[44]=1000;s[45]=300;s[14]=0; // ignore already corrected output
    Capture a,b,bad;Draft draft;
    for(int i=0;i<60;++i)a.add(s,0,0);
    assert(draft.accept(a,0)&&draft.steps==1&&draft.hand.leak[0]==300);
    s[45]=1000;
    for(int i=0;i<60;++i)bad.add(s,0,1);
    assert(!draft.accept(bad,1)&&draft.steps==1);
    s[44]=180;
    for(int i=0;i<60;++i)b.add(s,0,1);
    assert(draft.accept(b,1)&&draft.steps==3&&draft.hand.leak[1]==180);
    Config cfg{};cfg[0]=draft.hand;
    char file[]="/tmp/frame-pair-test-XXXXXX";int fd=mkstemp(file);assert(fd>=0);close(fd);
    assert(save(file,cfg));auto reload=read(file);assert(reload[0].leak==cfg[0].leak&&reload[1].mode==1);
    bool legacy=true;
    read(file,&legacy);assert(!legacy);
    {std::ofstream old(file);old<<"FRAME_SEPARATION_1 0 1 0 0 0 1000 0 1000 0 1 0 0 0 1000 0 1000";}
    auto old=read(file,&legacy);assert(legacy);
    frame_settings::Profile profile;
    for(auto& finger:profile.fingers)finger={true,false,0.,1.};
    profile.fingers[3].threshold=.12;
    profile.fingers[6].dynamic=true;
    profile.fingers[7].dynamic=true;
    frame_beta::Baselines learned{};
    learned[6]=frame_beta::Baseline{"test",.11};
    migrate(profile,old,learned);
    assert(profile.fingers[2].threshold==.25&&profile.fingers[3].threshold==.12);
    assert(profile.fingers[6].dynamic&&!profile.fingers[7].dynamic&&profile.fingers[7].threshold==.25);
    assert(profile.fingers[0].threshold==0.&&profile.fingers[5].threshold==0.);
    preset(profile);assert(isPreset(profile,0)&&isPreset(profile,1));
    profile.fingers[2].threshold=.20;
    profile.fingers[3].threshold=0.;
    assert(!isPreset(profile,0)&&isPreset(profile,1));
    assert(save(file,old));
    auto current=read(file,&legacy);
    if(legacy)migrate(profile,current,learned);
    assert(profile.fingers[2].threshold==.20&&profile.fingers[3].threshold==0.);
    profile.fingers[6].fullTouch=.27;preset(profile);
    assert(profile.fingers[6].threshold<=.221&&profile.fingers[6].fullTouch==.27);
    assert(save(file,cfg));
    cfg[0].leak[1]=601;assert(!save(file,cfg)&&read(file)[0].leak[1]==180);unlink(file);
    {std::ofstream old(file);old<<"FRAME_THUMB_SPACE_1 1 -16 -10 25 0 -10 5 18";}
    auto centres=live_meter::zones(file);assert(centres[0].centre[1]==-2&&centres[1].centre[1]==5);
    centres[0].centre[1]=-10;assert(live_meter::saveZones(file,centres)&&live_meter::zones(file)[0].centre[1]==-10);unlink(file);
    s[48]=20;b.add(s,0,1);assert(b.learn()==-1);
    Capture weak,unstable,narrow;for(int i=0;i<60;++i){s[44]=650;s[45]=100;weak.add(s,0,0);
        s[44]=1000;s[45]=i%2?300:80;unstable.add(s,0,0);}
    s[48]=800;s[45]=100;for(int i=0;i<60;++i)narrow.add(s,0,0);
    assert(weak.learn()<0&&unstable.learn()<0&&narrow.learn()<0);
}
