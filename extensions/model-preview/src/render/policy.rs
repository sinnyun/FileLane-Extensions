//! Cost-based policy for cold, single-shot Windows thumbnail jobs.
const MAX_FAST_TRIANGLES: usize = 100_000;
const MAX_FAST_TEXTURE_BYTES: usize = 4 * 1024 * 1024;
const MAX_FAST_MATERIALS: usize = 16;
const MAX_FAST_DIMENSION: u32 = 256;
const MAX_FAST_PROJECTED_OVERDRAW: f64 = 64.0;

/// Area of all projected triangles divided by the model bounds area:
/// detect redundant fill even for modest triangle counts.
pub(super) fn excessive_overdraw(twice_area: f64, bounds_area: f64) -> bool {
    if !twice_area.is_finite() || !bounds_area.is_finite() {
        return true;
    }
    if bounds_area <= 0.0 {
        return twice_area > 0.0;
    }
    twice_area > 2.0 * bounds_area * MAX_FAST_PROJECTED_OVERDRAW
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Backend {
    Hardware,
    Warp,
}
impl Backend {
    pub(super) fn opposite(self) -> Self {
        match self {
            Self::Hardware => Self::Warp,
            Self::Warp => Self::Hardware,
        }
    }
}

/// FileLane LOD0/LOD1 thumbnails cost less to start on WARP for bounded
/// workloads; high-resolution images and larger scenes use hardware first.
pub(super) fn choose(
    thumbnail: bool,
    width: u32,
    height: u32,
    triangles: usize,
    texture_bytes: usize,
    materials: usize,
) -> Backend {
    if thumbnail
        && width <= MAX_FAST_DIMENSION
        && height <= MAX_FAST_DIMENSION
        && triangles <= MAX_FAST_TRIANGLES
        && texture_bytes <= MAX_FAST_TEXTURE_BYTES
        && materials <= MAX_FAST_MATERIALS
    {
        Backend::Warp
    } else {
        Backend::Hardware
    }
}

/// A failed graphics backend is tried only once. We preserve diagnostics
/// from both attempts if neither succeeds, without masking errors as a PNG.
pub(super) fn with_fallback<T>(
    preferred: Backend,
    mut attempt: impl FnMut(Backend) -> Result<T, String>,
) -> Result<T, String> {
    attempt(preferred).or_else(|first| {
        let fallback = preferred.opposite();
        attempt(fallback).map_err(|second| {
            format!(
                "Offscreen rendering unavailable ({preferred:?}: {first}; {fallback:?}: {second})"
            )
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_thumbnail_including_boundary_uses_warp() {
        for size in [64, 256] {
            assert_eq!(
                choose(true, size, size, 100_000, 4 * 1024 * 1024, 16),
                Backend::Warp
            );
        }
    }

    #[test]
    fn every_complexity_dimension_and_preview_uses_hardware() {
        for args in [
            (false, 64, 64, 1, 0, 1),
            (true, 257, 256, 1, 0, 1),
            (true, 256, 257, 1, 0, 1),
            (true, 256, 256, 100_001, 0, 1),
            (true, 256, 256, 1, 4 * 1024 * 1024 + 1, 1),
            (true, 256, 256, 1, 0, 17),
        ] {
            assert_eq!(
                choose(args.0, args.1, args.2, args.3, args.4, args.5),
                Backend::Hardware
            );
        }
    }

    #[test]
    fn projected_fill_detects_extreme_layering() {
        assert!(!excessive_overdraw(2.0 * 64.0, 1.0));
        assert!(excessive_overdraw(2.0 * 64.01, 1.0));
        assert!(!excessive_overdraw(4.0, 1.0));
        assert!(excessive_overdraw(1.0, 0.0));
        assert!(excessive_overdraw(f64::NAN, 1.0));
        assert!(!excessive_overdraw(0.0, 0.0));
    }

    #[test]
    fn falls_back_once_in_both_directions_and_reports_both_failures() {
        for preferred in [Backend::Warp, Backend::Hardware] {
            let mut calls = Vec::new();
            let output = with_fallback(preferred, |b| {
                calls.push(b);
                if b == preferred {
                    Err("first failed".into())
                } else {
                    Ok(42)
                }
            });
            assert_eq!(output, Ok(42));
            assert_eq!(calls, [preferred, preferred.opposite()]);
            let fatal =
                with_fallback::<()>(preferred, |b| Err(format!("{b:?} failed"))).unwrap_err();
            assert!(fatal.contains("Warp failed") && fatal.contains("Hardware failed"));
            calls.clear();
            assert!(with_fallback(preferred, |b| {
                calls.push(b);
                Ok(())
            })
            .is_ok());
            assert_eq!(calls, [preferred]);
        }
    }
}
