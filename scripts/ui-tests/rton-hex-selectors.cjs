// A recycled cell has a stable test ID; its accessible label carries the
// current byte address, not the address when NSH created the cell.
function hexCellsSelector(pane = 'hex') {
  return `[data-testid="rton-${pane}-byte"]`;
}

function hexAddress(offset) {
  return offset.toString(16).toUpperCase().padStart(8, '0');
}

function hexByteSelector(offset, pane = 'hex') {
  return `${hexCellsSelector(pane)}[aria-label^="${hexAddress(offset)}: "]`;
}

module.exports = { hexAddress, hexByteSelector, hexCellsSelector };
