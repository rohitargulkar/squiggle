// Types for Apple's private MultitouchSupport framework, the only way to see raw
// finger positions system-wide. Functions are looked up at runtime with dlsym.
#pragma once
#include <CoreFoundation/CoreFoundation.h>
#include <stdint.h>

typedef struct { float x, y; } MTPoint;
typedef struct { MTPoint position, velocity; } MTVector;

typedef struct {
    int32_t frame;
    double timestamp;
    int32_t identifier;
    int32_t state;            // 3 = touching down, 4 = touching
    int32_t fingerID;
    int32_t handID;
    MTVector normalized;      // 0...1, origin bottom-left
    float size;
    int32_t unknown1;
    float angle, majorAxis, minorAxis;
    MTVector absolute;
    int32_t unknown2, unknown3;
    float density;
} MTTouch;

typedef void *MTDeviceRef;
typedef int32_t (*MTFrameCallback)(MTDeviceRef device, MTTouch *touches, int32_t count,
                                   double timestamp, int32_t frame);
typedef CFArrayRef (*MTDeviceCreateListFn)(void);
typedef void (*MTRegisterFn)(MTDeviceRef, MTFrameCallback);
typedef int32_t (*MTStartFn)(MTDeviceRef, int32_t);
typedef int32_t (*MTStopFn)(MTDeviceRef);
typedef int32_t (*MTDimensionsFn)(MTDeviceRef, int32_t *width, int32_t *height);
