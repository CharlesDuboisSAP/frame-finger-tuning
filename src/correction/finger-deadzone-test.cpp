#include "finger-deadzone.hpp"
#include <cassert>
#include <cmath>
#include <iostream>
#include <limits>
using namespace frame_correction;
int main(){
    assert(std::abs(frame_correction::manualThreshold(.8,.5)-.45)<1e-6);
    assert(std::abs(frame_correction::fullTouchEndpoint(.8,.5)-.85)<1e-6);
    assert(frame_correction::manualThreshold(-.01,.5)==0.);

 FingerDeadzone leftPinky,rightPinky;
 DeadzoneSettings s;s.enabled=true;s.manual=.6;
 assert(leftPinky.map(.5,s)==0);assert(std::abs(leftPinky.map(.8,s)-.5)<1e-9);
 assert(leftPinky.map(1,s)==1);
 s.fullTouch=.8;
 assert(leftPinky.map(.8,s)==1);
 assert(std::abs(leftPinky.map(.7,s)-.5)<1e-9);
 s.fullTouch=1.;
 s.mode=DeadzoneMode::Dynamic;
 assert(leftPinky.map(.8,s)==.8);
 s.fullTouch=.8;
 assert(!leftPinky.ready()&&leftPinky.threshold(s)==.01);
 assert(leftPinky.map(.01,s)==0.&&leftPinky.map(.8,s)==1.);
 assert(rightPinky.setLearnedBaseline(0.,s)&&rightPinky.threshold(s)==.01);
 rightPinky.reset();
 s.fullTouch=1.;
 assert(!leftPinky.observe(.6,.1,false,false,s));assert(!leftPinky.ready());
 assert(leftPinky.observe(.6,.1,true,false,s));assert(!rightPinky.ready());
 auto before=leftPinky.threshold(s);
 assert(!leftPinky.observe(.8,.1,true,true,s));assert(leftPinky.threshold(s)==before);
 assert(leftPinky.observe(.8,.1,true,false,s));
 assert(std::abs(leftPinky.threshold(s)-before-.002)<1e-9);
 assert(!leftPinky.observe(1,.1,true,false,s));
 assert(!leftPinky.observe(.8,10,true,false,s));
 auto nan=std::numeric_limits<double>::quiet_NaN();
 assert(!leftPinky.observe(nan,.1,true,false,s));assert(std::isnan(leftPinky.map(nan,s)));
 s.enabled=false;assert(leftPinky.map(.8,s)==.8);
 leftPinky.reset();assert(!leftPinky.ready());
 std::cout<<"PASS: manual mapping, dynamic explicit extension, freeze, rate limit, saturation rejection, independent state, reset, bypass\n";
}
