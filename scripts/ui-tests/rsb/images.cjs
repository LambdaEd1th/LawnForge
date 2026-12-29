const fs = require('node:fs');

async function png(page, width, rgba) {
  const encoded = await page.evaluate(({ width, rgba }) => {
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = width;
    if (rgba) {
      const cx = canvas.getContext('2d');
      const image = cx.createImageData(width, width);
      for (let i = 0; i < image.data.length; i += 4) image.data.set(rgba, i);
      cx.putImageData(image, 0, 0);
    }
    return canvas.toDataURL('image/png').split(',')[1];
  }, { width, rgba });
  return Buffer.from(encoded, 'base64');
}

async function readPng(page, download) {
  return readPngBytes(page, fs.readFileSync(await download.path()));
}

async function readPngBytes(page, bytes) {
  const encoded = bytes.toString('base64');
  return page.evaluate(async encoded => {
    const image = new Image();
    image.src = `data:image/png;base64,${encoded}`;
    await image.decode();
    const canvas = document.createElement('canvas');
    canvas.width = image.naturalWidth;
    canvas.height = image.naturalHeight;
    const cx = canvas.getContext('2d');
    cx.drawImage(image, 0, 0);
    return { size: [canvas.width, canvas.height], pixel: [...cx.getImageData(0, 0, 1, 1).data] };
  }, encoded);
}

async function alpha(page, bytes) {
  return page.evaluate(async encoded => {
    const bitmap = await new Promise((resolve, reject) => {
      const img = new Image();
      img.onload = () => resolve(img);
      img.onerror = reject;
      img.src = 'data:image/png;base64,' + encoded;
    });
    const canvas = document.createElement('canvas');
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const context = canvas.getContext('2d');
    context.drawImage(bitmap, 0, 0);
    return [...context.getImageData(0, 0, canvas.width, canvas.height).data].filter((_, i) => i % 4 === 3);
  }, bytes.toString('base64'));
}

module.exports = { alpha, png, readPng, readPngBytes };
