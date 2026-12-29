//! Pictures of phones with the imaging component of Windows, which reads HEIC if the extension for it is there. Windows 11
//! has it, and otherwise it comes from the store.

use anyhow::{Context as _, ensure};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};

pub fn decode(file: &[u8]) -> anyhow::Result<([u32; 2], Vec<u8>)> {
    // SAFETY: as in wincodec.h. The file lives until the end, and the room for the pixels is as large as it says.
    unsafe {
        // If the thread has been set up in another way, that will do as well.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let make: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = make.CreateStream()?;
        stream.InitializeFromMemory(file)?;
        let all =
            make.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand);
        let all = all.context(
            "pictures from an iPhone (HEIC) need the HEIF extension from the Microsoft Store",
        )?;
        let first = all.GetFrame(0)?;
        let to = make.CreateFormatConverter()?;
        to.Initialize(
            &first,
            &GUID_WICPixelFormat32bppRGBA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let (mut w, mut h) = (0, 0);
        to.GetSize(&mut w, &mut h)?;
        ensure!(
            u64::from(w) * u64::from(h) <= super::super::MOST,
            "the image is too large"
        );
        let mut rgba = vec![0; w as usize * h as usize * 4];
        to.CopyPixels(std::ptr::null(), w * 4, &mut rgba)?;
        Ok(([w, h], rgba))
    }
}
