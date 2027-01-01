#import <Foundation/Foundation.h>
#include <cmath>
#include <vector>

// The recorder clips at both +limit and −limit.
NSIndexSet *clippedFrames(const std::vector<float>& samples, float limit) {
    NSMutableIndexSet *hits = [NSMutableIndexSet indexSet];
    auto clips = [limit](float x) { return std::abs(x) >= limit; };

    for (std::size_t i = 0; i < samples.size(); ++i) {
        if (clips(samples[i]))
            [hits addIndex:i];
    }
    return [hits copy];
}
