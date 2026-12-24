# level5-block-compression

A fork of [block_compression](https://github.com/hasenbanck/block_compression) 0.11.0
by Nils Hasenbanck. Use the original unless you need one of these:

- a signed BC6H (SF16) encoder and decoder, on the CPU:
  `CompressionVariant::BC6HSigned`
- CPU encoding of images whose sides are not a multiple of 4
- the fixed BC6H decompress helpers for RGBA16F and RGBA32F, which mixed up pixels
  and panicked on images wider than one block

```toml
[dependencies]
block_compression = { package = "level5-block-compression", version = "0.11" }
```

The rest is the original README.

Texture block compression using WGPU compute shader.
The shaders are a port of Intel's ISPC Texture Compressor's kernel to WGSL compute shader.

Tested with the following backends:

* DX12
* Metal
* Vulkan

## Supported block compressions

Currently supported block compressions are:

* BC1
* BC2
* BC3
* BC4
* BC5
* BC6H
* BC7

## DX12 pipeline creation

The pipeline creation for BC7 and especially BC6H takes a long time under DX12. The DXC compiler seems to take a very
long time to compile the shader. For this reason we moved them behind features, which are included in the default
features.

## License

This project is licensed under the [MIT](LICENSE) license.
