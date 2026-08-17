//! CPU tests for the signed BC6H (SF16) encode path.
//!
//! No shipped GPU is required: everything runs through `compress_rgba16` and
//! the CPU decoder. The content is synthetic and deliberately contains
//! negative samples, which is the only thing that separates SF16 from UF16.

#![cfg(feature = "bc6h")]

use block_compression::{
    decode::decompress_blocks_as_rgba32f, encode::compress_rgba16, BC6HSettings, CompressionVariant,
};
use half::f16;

/// HDR PSNR in dB over RGB, peak = max abs reference sample.
fn psnr(reference: &[f32], test: &[f32]) -> f64 {
    let mut squared_error = 0.0_f64;
    let mut peak = 0.0_f64;
    let mut samples = 0u64;

    for (r, t) in reference.chunks_exact(4).zip(test.chunks_exact(4)) {
        for channel in 0..3 {
            let diff = r[channel] as f64 - t[channel] as f64;
            squared_error += diff * diff;
            peak = peak.max((r[channel] as f64).abs());
            samples += 1;
        }
    }

    if squared_error == 0.0 {
        return f64::INFINITY;
    }

    10.0 * (peak * peak * samples as f64 / squared_error).log10()
}

/// A smooth RGBA16F gradient running from negative to positive values.
fn negative_gradient(width: u32, height: u32) -> Vec<f16> {
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);

    for y in 0..height {
        for x in 0..width {
            let fx = x as f32 / (width.max(2) - 1) as f32;
            let fy = y as f32 / (height.max(2) - 1) as f32;

            pixels.push(f16::from_f32(-2.0 + 5.0 * fx));
            pixels.push(f16::from_f32(-1.5 + 3.0 * fy));
            pixels.push(f16::from_f32((fx - fy) * 2.5));
            pixels.push(f16::ZERO);
        }
    }

    pixels
}

/// Encodes and decodes through the given variant. Dimensions that are not a
/// multiple of 4 are decoded at the padded size and cropped back.
fn round_trip(variant: CompressionVariant, pixels: &[f16], width: u32, height: u32) -> Vec<f32> {
    let mut blocks = vec![0u8; variant.blocks_byte_size(width, height)];
    compress_rgba16(variant, pixels, &mut blocks, width, height, width * 4);

    let padded_width = width.next_multiple_of(4);
    let padded_height = height.next_multiple_of(4);
    let mut padded = vec![0.0_f32; (padded_width * padded_height * 4) as usize];
    decompress_blocks_as_rgba32f(variant, padded_width, padded_height, &blocks, &mut padded);

    let mut output = vec![0.0_f32; (width * height * 4) as usize];
    for y in 0..height as usize {
        for x in 0..width as usize {
            let source = (y * padded_width as usize + x) * 4;
            let destination = (y * width as usize + x) * 4;
            output[destination..destination + 4].copy_from_slice(&padded[source..source + 4]);
        }
    }

    output
}

fn reference_f32(pixels: &[f16]) -> Vec<f32> {
    pixels.iter().map(|value| value.to_f32()).collect()
}

#[test]
fn sf16_preserves_negative_content() {
    let (width, height) = (16, 16);
    let pixels = negative_gradient(width, height);
    let reference = reference_f32(&pixels);

    let variant = CompressionVariant::BC6HSigned(BC6HSettings::fast());
    let decoded = round_trip(variant, &pixels, width, height);

    let quality = psnr(&reference, &decoded);
    assert!(
        quality > 20.0,
        "SF16 round trip lost the signal: {quality:.1} dB"
    );

    let decoded_min = decoded
        .chunks_exact(4)
        .flat_map(|pixel| &pixel[..3])
        .fold(f32::INFINITY, |min, &value| min.min(value));
    assert!(
        decoded_min < -1.0,
        "SF16 dropped the negative samples: min {decoded_min}"
    );
}

#[test]
fn uf16_clamps_negative_content() {
    let (width, height) = (16, 16);
    let pixels = negative_gradient(width, height);

    let variant = CompressionVariant::BC6H(BC6HSettings::fast());
    let decoded = round_trip(variant, &pixels, width, height);

    let decoded_min = decoded
        .chunks_exact(4)
        .flat_map(|pixel| &pixel[..3])
        .fold(f32::INFINITY, |min, &value| min.min(value));
    assert!(
        decoded_min >= 0.0,
        "UF16 must not produce negative samples: min {decoded_min}"
    );
}

#[test]
fn sf16_all_presets_round_trip() {
    let (width, height) = (16, 16);
    let pixels = negative_gradient(width, height);
    let reference = reference_f32(&pixels);

    let presets = [
        BC6HSettings::very_fast(),
        BC6HSettings::fast(),
        BC6HSettings::basic(),
        BC6HSettings::slow(),
        BC6HSettings::very_slow(),
    ];

    for (index, settings) in presets.into_iter().enumerate() {
        let variant = CompressionVariant::BC6HSigned(settings);
        let decoded = round_trip(variant, &pixels, width, height);
        let quality = psnr(&reference, &decoded);
        assert!(
            quality > 20.0,
            "SF16 preset {index} lost the signal: {quality:.1} dB"
        );
    }
}

/// Replicates the right and bottom edges up to the next multiple of 4, the
/// external padding an encoder caller previously had to apply.
fn pad_to_multiple_of_4(pixels: &[f16], width: u32, height: u32) -> (Vec<f16>, u32, u32) {
    let padded_width = width.next_multiple_of(4);
    let padded_height = height.next_multiple_of(4);

    let mut padded = vec![f16::ZERO; (padded_width * padded_height * 4) as usize];
    for y in 0..padded_height {
        let source_y = y.min(height - 1);
        for x in 0..padded_width {
            let source_x = x.min(width - 1);
            let source = ((source_y * width + source_x) * 4) as usize;
            let destination = ((y * padded_width + x) * 4) as usize;
            padded[destination..destination + 4].copy_from_slice(&pixels[source..source + 4]);
        }
    }

    (padded, padded_width, padded_height)
}

#[test]
fn non_multiple_of_4_dimensions_match_explicit_padding() {
    for (width, height) in [(2, 2), (1, 1), (6, 2), (5, 7)] {
        let pixels = negative_gradient(width, height);
        let (padded, padded_width, padded_height) = pad_to_multiple_of_4(&pixels, width, height);

        for variant in [
            CompressionVariant::BC6H(BC6HSettings::fast()),
            CompressionVariant::BC6HSigned(BC6HSettings::fast()),
        ] {
            let mut direct = vec![0u8; variant.blocks_byte_size(width, height)];
            compress_rgba16(variant, &pixels, &mut direct, width, height, width * 4);

            let mut explicit = vec![0u8; variant.blocks_byte_size(padded_width, padded_height)];
            compress_rgba16(
                variant,
                &padded,
                &mut explicit,
                padded_width,
                padded_height,
                padded_width * 4,
            );

            assert_eq!(
                direct, explicit,
                "{width}x{height} direct encode must match the explicitly padded encode"
            );
        }
    }
}

#[test]
fn tiny_surfaces_round_trip() {
    // A 2x2 and a 1x1 mip tail: one partial block each, gentle content the
    // way a real mip chain tail carries it.
    for (width, height) in [(2, 2), (1, 1)] {
        let pixels: Vec<f16> = negative_gradient(width, height)
            .into_iter()
            .map(|value| f16::from_f32(value.to_f32() * 0.25 - 0.5))
            .collect();
        let reference = reference_f32(&pixels);

        let variant = CompressionVariant::BC6HSigned(BC6HSettings::fast());
        let decoded = round_trip(variant, &pixels, width, height);
        let quality = psnr(&reference, &decoded);
        assert!(
            quality > 20.0,
            "{width}x{height} round trip lost the signal: {quality:.1} dB"
        );
    }
}
