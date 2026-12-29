const assert = require('node:assert/strict');

// NSH draws the field on an ancestor of the transparent native input.
// Browsers also supply their own placeholder color unless we set one.
async function assertInputContrast(field) {
  const result = await field.evaluate(input => {
    const rgb = color => color.match(/[\d.]+/g).map(Number);
    const luminance = channels => channels.slice(0, 3)
      .map(channel => channel / 255)
      .map(c => c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)
      .reduce((sum, c, i) => sum + c * [0.2126, 0.7152, 0.0722][i], 0);
    let bg;
    for (let node = input; node; node = node.parentElement) {
      const color = rgb(getComputedStyle(node).backgroundColor);
      if (color[3] === 0) continue;
      if (color.length !== 3) throw new Error('Expected an opaque input surface');
      bg = color;
      break;
    }
    if (!bg) throw new Error('No opaque surface behind the input');
    const contrast = style => {
      const ink = rgb(style.color);
      const alpha = (ink[3] ?? 1) * Number(style.opacity);
      const fg = luminance(bg.map((channel, i) => ink[i] * alpha + channel * (1 - alpha)));
      const surface = luminance(bg);
      return (Math.max(fg, surface) + 0.05) / (Math.min(fg, surface) + 0.05);
    };
    return {
      hint: input.placeholder,
      text: contrast(getComputedStyle(input)),
      placeholder: contrast(getComputedStyle(input, '::placeholder')),
    };
  });
  assert.ok(result.hint && Math.min(result.text, result.placeholder) >= 4.5,
    `Input text and placeholder contrast: ${JSON.stringify(result)}`);
}

module.exports = { assertInputContrast };
