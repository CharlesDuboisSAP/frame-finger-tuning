#pragma once
#include <array>
#include <cstdint>
#include <sstream>
#include <string>

namespace frame_touch {
struct Sample {
    int raw=-1;
    int cutoff=-1;
    bool operator==(const Sample& other) const { return raw==other.raw&&cutoff==other.cutoff; }
};
using Fingers=std::array<Sample,8>;

inline Fingers parse(const std::string& text,int64_t now){
    if(text.size()>192)return {};
    std::istringstream data(text);
    std::string tag,extra;
    int64_t stamp=0;
    if(!(data>>tag>>stamp)||tag!="FRAME_TOUCH_1"||stamp<0||stamp>now||now-stamp>1)return {};
    Fingers samples;
    for(auto& sample:samples){
        if(!(data>>sample.raw>>sample.cutoff)||sample.raw < -1||sample.raw>1000||
           sample.cutoff < -1||sample.cutoff>950)return {};
    }
    if(data>>extra)return {};
    return samples;
}
}
