#pragma once
#include "live-meters.hpp"
#include "frame-settings-profile.hpp"
#include "frame-dynamic-baselines.hpp"
#include "finger-deadzone.hpp"
namespace separation {
using Range=std::array<int,4>;
using Sample=live_meter::Samples;
inline Range ranges(const Sample& s,int side){
    int i=48+side*4;return {s[i],s[i+1],s[i+2],s[i+3]};
}
inline bool wide(const Range& w){
    return w[0]>=0&&w[2]>=0&&w[1]<=1000&&w[3]<=1000&&w[1]-w[0]>=200&&w[3]-w[2]>=200;
}
struct Hand {
    bool saved=false;
    int mode=1; // off, simple, measured
    std::array<int,2> leak{}; // ring into pinky, pinky into ring (per mille)
    Range window{0,1000,0,1000};
    bool valid()const{return (mode!=2||saved)&&mode>=0&&mode<=2&&wide(window)&&leak[0]>=0&&leak[0]<=600&&leak[1]>=0&&leak[1]<=600;}
};
using Config=std::array<Hand,2>;
// A preset writes ordinary editable thresholds. Never subtract another
// fraction of the already calibrated signal in the skeleton callback.
inline void preset(frame_settings::Profile& p){
    for(unsigned row=0;row<8;++row)if(row%4>=2){
        auto& f=p.fingers[row];
        f.selected=true;f.dynamic=false;
        f.threshold=frame_correction::manualThreshold(.25,f.fullTouch);
    }
}
inline bool isPreset(const frame_settings::Profile& p,int side){
    for(int i=2;i<4;++i){
        const auto& f=p.fingers[4*side+i];
        if(!f.selected||f.dynamic||std::abs(f.threshold-.25)>1e-6)return false;
    }
    return true;
}
inline void migrate(frame_settings::Profile& p,const Config& cfg,const frame_beta::Baselines& baselines){
    for(unsigned row=0;row<8;++row){
        if(row%4<2||cfg[row/4].mode!=1)continue;
        auto& f=p.fingers[row];
        if(!f.selected||(f.dynamic?bool(baselines[row]):f.threshold!=0.))continue;
        f.dynamic=false;
        f.threshold=frame_correction::manualThreshold(.25,f.fullTouch);
    }
}
inline Config read(const std::string& file,bool* legacy=nullptr){
    std::ifstream f(file);std::string tag;Config c{};
    if(!(f>>tag)||(tag!="FRAME_SEPARATION_1"&&tag!="FRAME_SEPARATION_2"))return {};
    const bool old=tag=="FRAME_SEPARATION_1";
    for(auto& h:c){
        if(!(f>>h.saved>>h.mode>>h.leak[0]>>h.leak[1]))return {};
        for(int& x:h.window)if(!(f>>x))return {};
        if(!h.valid())return {};
    }
    if(f>>tag)return {};
    if(legacy)*legacy=old;
    return c;
}
inline bool save(const std::string& file,const Config& c){
    std::ostringstream body;body<<"FRAME_SEPARATION_2";
    for(auto h:c){
        if(!h.valid())return false;
        body<<' '<<h.saved<<' '<<h.mode<<' '<<h.leak[0]<<' '<<h.leak[1];
        for(int x:h.window)body<<' '<<x;
    }
    std::string tmp=file+".tmp-XXXXXX";int fd=mkstemp(tmp.data());if(fd<0)return false;
    std::string s=body.str()+"\n";bool ok=write(fd,s.data(),s.size())==static_cast<ssize_t>(s.size());
    if(close(fd)!=0)ok=false;
    if(ok&&!std::rename(tmp.c_str(),file.c_str()))return true;
    unlink(tmp.c_str());return false;
}
struct Capture {
    Range window{};
    std::vector<int> bend,adjacent;
    bool changed=false;
    void add(const Sample& s,int side,int direction){
        int a=s[44+2*side+direction],b=s[44+2*side+1-direction];
        if(a<0||b<0)return;
        if(bend.empty())window=ranges(s,side);
        if(ranges(s,side)!=window)changed=true;
        bend.push_back(a);adjacent.push_back(b);
    }
    int learn()const{
        auto n=bend.size();if(n<12||changed||!wide(window))return -1;
        auto a=bend,b=adjacent;
        std::sort(a.begin(),a.end());std::sort(b.begin(),b.end());
        if(a[n/5]<750||a[4*n/5]-a[n/5]>130||b[4*n/5]-b[n/5]>110)return -1;
        int ratio=(1000*b[n/2]+a[n/2]/2)/a[n/2];
        return ratio>600?-1:ratio<30?0:ratio;
    }
};
struct Draft {
    Hand hand{};unsigned steps=0;
    bool accept(const Capture& capture,int direction){
        int value=capture.learn();if(value<0)return false;
        if(hand.window!=capture.window)steps=0;
        hand.window=capture.window;hand.mode=2;hand.saved=true;hand.leak[direction]=value;
        steps|=1u<<direction;return true;
    }
};
}
