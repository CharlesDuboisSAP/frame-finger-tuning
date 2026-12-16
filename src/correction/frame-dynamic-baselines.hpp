#pragma once
#include <array>
#include <cmath>
#include <cstdint>
#include <iomanip>
#include <optional>
#include <sstream>
#include <string>

namespace frame_beta {
struct Baseline {
    std::string serial;
    double value;
};
using Baselines=std::array<std::optional<Baseline>,8>;

inline std::string serializeBaselines(const Baselines& values,uint64_t reset=0){
    std::ostringstream file;
    if(reset)file<<"FRAME_DYNAMIC_BASELINES_2 "<<reset<<'\n';
    else file<<"FRAME_DYNAMIC_BASELINES_1\n";
    file<<std::setprecision(17);
    for(unsigned row=0;row<values.size();++row)
        if(values[row])file<<row<<' '<<std::quoted(values[row]->serial)<<' '<<values[row]->value<<'\n';
    return file.str();
}

inline Baselines parseBaselines(const std::string& body,uint64_t expectedReset=0){
    if(body.size()>4096)return {};
    std::istringstream file(body);
    std::string tag;
    if(!(file>>tag))return {};
    uint64_t reset=0;
    if(tag=="FRAME_DYNAMIC_BASELINES_2"){
        if(!(file>>reset)||!reset)return {};
    }else if(tag!="FRAME_DYNAMIC_BASELINES_1")return {};
    if(reset!=expectedReset)return {};
    Baselines values{};
    file>>std::ws;
    while(!file.eof()){
        unsigned row=0;
        Baseline value{};
        if(!(file>>row>>std::quoted(value.serial)>>value.value)||row>=values.size()||values[row]||
           value.serial.empty()||value.serial.size()>128||!std::isfinite(value.value)||
           value.value<0.||value.value>.95)return {};
        values[row]=std::move(value);
        file>>std::ws;
    }
    return values;
}
}
