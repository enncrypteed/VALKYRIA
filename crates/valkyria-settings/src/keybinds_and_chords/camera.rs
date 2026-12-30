/// Adapted from `net.minecraft.util.MouseFilter` from Minecraft 1.8.9.
///
/// Low-pass velocity-damped smoothing filter used for cinematic smooth camera yaw and pitch motion.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MouseFilter {
    /// Accumulated target sum (`field_76336_a` / `targetValue`).
    target_value: f32,
    /// Accumulated emitted sum (`field_76334_b` / `remainingValue`).
    remaining_value: f32,
    /// Exponentially damped rate limiter (`field_76335_c` / `lastAmount`).
    last_amount: f32,
}

impl MouseFilter {
    /// Creates a zero-initialized [`MouseFilter`].
    pub const fn new() -> Self {
        Self {
            target_value: 0.0,
            remaining_value: 0.0,
            last_amount: 0.0,
        }
    }

    /// Adapted from `MouseFilter.smooth(float p_76333_1_, float p_76333_2_)`.
    ///
    /// ```java
    /// this.targetValue += p_76333_1_;
    /// p_76333_1_ = (this.targetValue - this.remainingValue) * p_76333_2_;
    /// this.lastAmount += (p_76333_1_ - this.lastAmount) * 0.5F;
    /// if (p_76333_1_ > 0.0F && p_76333_1_ > this.lastAmount
    ///     || p_76333_1_ < 0.0F && p_76333_1_ < this.lastAmount) {
    ///     p_76333_1_ = this.lastAmount;
    /// }
    /// this.remainingValue += p_76333_1_;
    /// return p_76333_1_;
    /// ```
    pub fn smooth(&mut self, mut delta: f32, sensitivity: f32) -> f32 {
        self.target_value += delta;
        delta = (self.target_value - self.remaining_value) * sensitivity;
        self.last_amount = self.last_amount + (delta - self.last_amount) * 0.5_f32;
        if (delta > 0.0_f32 && delta > self.last_amount)
            || (delta < 0.0_f32 && delta < self.last_amount)
        {
            delta = self.last_amount;
        }
        self.remaining_value += delta;
        delta
    }

    /// Adapted from `MouseFilter.reset()`.
    pub fn reset(&mut self) {
        self.target_value = 0.0;
        self.remaining_value = 0.0;
        self.last_amount = 0.0;
    }

    /// Returns the internal `targetValue` (`field_76336_a`).
    #[inline]
    pub const fn target_value(&self) -> f32 {
        self.target_value
    }

    /// Returns the internal `remainingValue` (`field_76334_b`).
    #[inline]
    pub const fn remaining_value(&self) -> f32 {
        self.remaining_value
    }

    /// Returns the internal `lastAmount` (`field_76335_c`).
    #[inline]
    pub const fn last_amount(&self) -> f32 {
        self.last_amount
    }
}

/// Adapted from Minecraft 1.8.9's cinematic smooth camera pipeline from
/// `EntityRenderer.updateRenderer()` and `EntityRenderer.updateCameraAndRender()`.
///
/// Wraps independent [`MouseFilter`] instances for yaw (`mouseFilterXAxis`) and
/// pitch (`mouseFilterYAxis`), tracks per-tick accumulated deltas and partial-tick
/// interpolation, and resets both filters whenever `smoothCamera` is toggled off.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SmoothCameraFilter {
    enabled: bool,
    yaw_filter: MouseFilter,
    pitch_filter: MouseFilter,
    smooth_cam_yaw: f32,
    smooth_cam_pitch: f32,
    smooth_cam_filter_x: f32,
    smooth_cam_filter_y: f32,
    smooth_cam_partial_ticks: f32,
}

impl SmoothCameraFilter {
    /// Creates a new [`SmoothCameraFilter`] with smooth camera disabled
    /// (matching vanilla `GameSettings.smoothCamera = false`).
    pub const fn new() -> Self {
        Self {
            enabled: false,
            yaw_filter: MouseFilter::new(),
            pitch_filter: MouseFilter::new(),
            smooth_cam_yaw: 0.0,
            smooth_cam_pitch: 0.0,
            smooth_cam_filter_x: 0.0,
            smooth_cam_filter_y: 0.0,
            smooth_cam_partial_ticks: 0.0,
        }
    }

    /// Returns whether cinematic smooth camera is currently enabled.
    #[inline]
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Sets `smoothCamera` on or off; immediately calls [`Self::reset`] when turning smooth camera off.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.reset();
        }
    }

    /// Toggles `smoothCamera` (mirroring `keyBindSmoothCamera.isPressed()` in
    /// `Minecraft.runTick`), automatically resetting both filters on toggle-off.
    pub fn toggle(&mut self) -> bool {
        let next = !self.enabled;
        self.set_enabled(next);
        next
    }

    /// Resets both yaw and pitch [`MouseFilter`] states and all accumulated
    /// smooth camera fields to zero.
    pub fn reset(&mut self) {
        self.yaw_filter.reset();
        self.pitch_filter.reset();
        self.smooth_cam_yaw = 0.0;
        self.smooth_cam_pitch = 0.0;
        self.smooth_cam_filter_x = 0.0;
        self.smooth_cam_filter_y = 0.0;
        self.smooth_cam_partial_ticks = 0.0;
    }

    /// Computes vanilla 1.8.9's cubic mouse sensitivity multiplier:
    /// `f = mouseSensitivity * 0.6 + 0.2; scale = f * f * f * 8.0`.
    #[inline]
    pub fn sensitivity_scale(mouse_sensitivity: f32) -> f32 {
        let f = mouse_sensitivity * 0.6_f32 + 0.2_f32;
        f * f * f * 8.0_f32
    }

    /// Adapted from `EntityRenderer.updateRenderer()` lines 263-276
    /// (called once per 20 Hz game tick).
    pub fn tick(&mut self, mouse_sensitivity: f32) {
        if self.enabled {
            let scale = Self::sensitivity_scale(mouse_sensitivity);
            self.smooth_cam_filter_x = self.yaw_filter.smooth(self.smooth_cam_yaw, 0.05_f32 * scale);
            self.smooth_cam_filter_y = self
                .pitch_filter
                .smooth(self.smooth_cam_pitch, 0.05_f32 * scale);
            self.smooth_cam_partial_ticks = 0.0;
            self.smooth_cam_yaw = 0.0;
            self.smooth_cam_pitch = 0.0;
        } else {
            self.smooth_cam_filter_x = 0.0;
            self.smooth_cam_filter_y = 0.0;
            self.yaw_filter.reset();
            self.pitch_filter.reset();
        }
    }

    /// Adapted from `EntityRenderer.updateCameraAndRender()` lines 848-869
    /// (called each render frame).
    ///
    /// Returns `(yaw_angles, pitch_angles)` ready to pass into `Entity.setAngles(yaw, pitch)`
    /// (where `Entity.setAngles` applies `rotationYaw += yaw * 0.15` and
    /// `rotationPitch -= pitch * 0.15`).
    pub fn apply_frame(
        &mut self,
        raw_dx: f32,
        raw_dy: f32,
        mouse_sensitivity: f32,
        invert_mouse: bool,
        partial_ticks: f32,
    ) -> (f32, f32) {
        let scale = Self::sensitivity_scale(mouse_sensitivity);
        let mut dx = raw_dx * scale;
        let mut dy = raw_dy * scale;
        let invert_sign: f32 = if invert_mouse { -1.0 } else { 1.0 };

        if self.enabled {
            self.smooth_cam_yaw += dx;
            self.smooth_cam_pitch += dy;
            let dt = partial_ticks - self.smooth_cam_partial_ticks;
            self.smooth_cam_partial_ticks = partial_ticks;
            dx = self.smooth_cam_filter_x * dt;
            dy = self.smooth_cam_filter_y * dt;
            (dx, dy * invert_sign)
        } else {
            self.smooth_cam_yaw = 0.0;
            self.smooth_cam_pitch = 0.0;
            (dx, dy * invert_sign)
        }
    }

    /// Same as [`Self::apply_frame`], additionally applying `Entity.setAngles`'s
    /// `0.15` degrees-per-unit conversion (`(delta_yaw_deg, delta_pitch_deg)`
    /// where positive `delta_pitch_deg` pitches downward, matching
    /// `rotationPitch -= pitch_angles * 0.15`).
    pub fn apply_frame_degrees(
        &mut self,
        raw_dx: f32,
        raw_dy: f32,
        mouse_sensitivity: f32,
        invert_mouse: bool,
        partial_ticks: f32,
    ) -> (f32, f32) {
        let (yaw_angles, pitch_angles) = self.apply_frame(
            raw_dx,
            raw_dy,
            mouse_sensitivity,
            invert_mouse,
            partial_ticks,
        );
        (
            (f64::from(yaw_angles) * 0.15_f64) as f32,
            -(f64::from(pitch_angles) * 0.15_f64) as f32,
        )
    }

    /// Direct per-step smoothing helper for callers driving yaw/pitch directly
    /// through the underlying [`MouseFilter`] pair when enabled, or passing
    /// deltas through unmodified when disabled.
    pub fn smooth_step(
        &mut self,
        delta_yaw: f32,
        delta_pitch: f32,
        sensitivity_factor: f32,
    ) -> (f32, f32) {
        if self.enabled {
            (
                self.yaw_filter.smooth(delta_yaw, sensitivity_factor),
                self.pitch_filter.smooth(delta_pitch, sensitivity_factor),
            )
        } else {
            (delta_yaw, delta_pitch)
        }
    }

    /// Read-only access to the underlying X-axis (yaw) [`MouseFilter`].
    #[inline]
    pub const fn yaw_filter(&self) -> &MouseFilter {
        &self.yaw_filter
    }

    /// Read-only access to the underlying Y-axis (pitch) [`MouseFilter`].
    #[inline]
    pub const fn pitch_filter(&self) -> &MouseFilter {
        &self.pitch_filter
    }

    /// Current per-tick smoothed yaw rate (`smoothCamFilterX`).
    #[inline]
    pub const fn smooth_cam_filter_x(&self) -> f32 {
        self.smooth_cam_filter_x
    }

    /// Current per-tick smoothed pitch rate (`smoothCamFilterY`).
    #[inline]
    pub const fn smooth_cam_filter_y(&self) -> f32 {
        self.smooth_cam_filter_y
    }
}
