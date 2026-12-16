#include "frame-beta-status.hpp"
#include <cassert>
using frame_beta::LearnOutcome;
using frame_beta::parseLearnResult;
int main(){
    const std::string id="0123456789abcdef";
    assert(frame_beta::parseBatchLearnResult("FRAME_LEARN_BATCH_1 10 "+id+" 0",id,11)==0u);
    assert(frame_beta::parseBatchLearnResult("FRAME_LEARN_BATCH_1 10 "+id+" 255",id,11)==255u);
    assert(!frame_beta::parseBatchLearnResult("FRAME_LEARN_BATCH_1 10 "+id+" 256",id,11));
    assert(!frame_beta::parseBatchLearnResult("FRAME_LEARN_BATCH_1 10 "+id+" 255",id,14));
    assert(parseLearnResult("FRAME_LEARN_RESULT_2 10 "+id+" 7 3 save_failed",id,11)==LearnOutcome::SaveFailed);
    assert(parseLearnResult("FRAME_LEARN_RESULT_2 10 "+id+" 7 2 insufficient",id,11)==LearnOutcome::Insufficient);
    assert(parseLearnResult("FRAME_LEARN_RESULT_2 10 "+id+" 7 63 applied",id,11)==LearnOutcome::Applied);
    assert(parseLearnResult("FRAME_LEARN_RESULT_2 10 "+id+" 7 2 applied",id,11)==LearnOutcome::Invalid);
    assert(parseLearnResult("FRAME_LEARN_RESULT_2 10 "+id+" 7 0 zero",id,11)==LearnOutcome::Applied);
    assert(parseLearnResult("FRAME_LEARN_RESULT_2 10 "+id+" 7 63 applied",id,14)==LearnOutcome::Invalid);
    assert(parseLearnResult("FRAME_LEARN_RESULT_2 10 "+id+" 7 63 applied","ffffffffffffffff",11)==LearnOutcome::Invalid);
}
