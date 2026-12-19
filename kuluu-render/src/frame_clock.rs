// research/xim util/Fps.kt — `internalFps = 60.0` is the clock every effect routine and
// particle generator is authored against (poc/MainTool.kt internalLoop feeds the raw elapsed frames to
// EffectManager). Only the skeleton domain is halved: poc/ActorManager.kt updateAll "In game,
// skeletal animations are only updated every other frame", see SKELETON_FRAME_DIVISOR. DAT stage
// durations count whole frames of this clock; DAT transition fields (CompletionMotion's HalfFrames)
// count half-frames, so a stored V plays as V/2 whole frames at ROUTINE_FPS.
pub const ROUTINE_FPS: f32 = 60.0;

// research/xim poc/ActorManager.kt updateAll — `elapsedFrames / 2f` into updateAnimation.
pub const SKELETON_FRAME_DIVISOR: f32 = 2.0;

// The rate the retail/vanilla client renders at, distinct from the 60 fps routine clock above.
// Anything authored per *rendered* frame — cloud texture-coordinate velocities, the targeted
// nameplate pulse — advances on this one.
pub const RETAIL_FPS: f32 = 30.0;
