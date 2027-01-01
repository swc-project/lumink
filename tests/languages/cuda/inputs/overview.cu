#include <cuda_runtime.h>

__global__ void countClips(const float *audio, int n, int *counts) {
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    // Threads past the last sample must still reach the barrier.
    bool clipped = i < n && fabsf(audio[i]) >= 1.0f;
    int hits = __syncthreads_count(clipped);
    if (threadIdx.x == 0) {
        counts[blockIdx.x] = hits;
    }
}

void meter(const float *audio, int n, int *counts, cudaStream_t stream) {
    if (n <= 0) return;
    constexpr int width = 256;
    int blocks = (n - 1) / width + 1;
    countClips<<<blocks, width, 0, stream>>>(audio, n, counts);
}
