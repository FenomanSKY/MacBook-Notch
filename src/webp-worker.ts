type Request = { bytes: ArrayBuffer; quality: number };

self.onmessage = async ({ data }: MessageEvent<Request>) => {
  try {
    const bytes = new Uint8Array(data.bytes);
    // Preserve animation. Canvas can encode a single frame only.
    if (bytes[12] === 86 && bytes[13] === 80 && bytes[14] === 56 && bytes[15] === 88 && (bytes[20] & 2)) {
      self.postMessage({ encoded: "" });
      return;
    }
    const bitmap = await createImageBitmap(new Blob([bytes], { type: "image/webp" }));
    try {
      if (bitmap.width * bitmap.height > 60_000_000) throw new Error("dimensions");
      const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
      canvas.getContext("2d")!.drawImage(bitmap, 0, 0);
      const blob = await canvas.convertToBlob({ type: "image/webp", quality: data.quality });
      if (blob.type !== "image/webp") throw new Error("encoder");
      const result = new Uint8Array(await blob.arrayBuffer());
      let encoded = "";
      if (result.length < bytes.length) {
        for (let i = 0; i < result.length; i += 0x6000) encoded += btoa(String.fromCharCode(...result.subarray(i, i + 0x6000)));
      }
      self.postMessage({ encoded });
    } finally { bitmap.close(); }
  } catch {
    self.postMessage({ error: "badInput" });
  }
};
export {};
