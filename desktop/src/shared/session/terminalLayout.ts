// Tab IDs are ephemeral. Only persist geometry, never live PTY identifiers.
export function terminalLayoutKey(taskId: string | undefined, number: number) {
  return `cala.terminal.layout.${taskId ?? 'global'}.${number}`;
}

export type Axis = 'width' | 'height';
export type Layout = string | Split;
type Split = {id: string; axis: Axis; fraction: number; a: Layout; b: Layout};
type Box = {left: number; top: number; width: number; height: number};

export function replacePane(tree: Layout, target: Layout, next: Layout | null): Layout | null {
  if (tree === target) return next;
  if (typeof tree === 'string') return tree;
  const a = replacePane(tree.a, target, next);
  const b = replacePane(tree.b, target, next);
  if (!a || !b) return a ?? b;
  return a === tree.a && b === tree.b ? tree : {...tree, a, b};
}

export function firstPane(tree: Layout): string {
  return typeof tree === 'string' ? tree : firstPane(tree.a);
}

const gap = 1;
function minimum(tree: Layout, axis: Axis): number {
  if (typeof tree === 'string') return axis === 'width' ? 220 : 116;
  const a = minimum(tree.a, axis), b = minimum(tree.b, axis);
  return tree.axis === axis ? a + gap + b : Math.max(a, b);
}

// Keep React children flat. Moving a shell beneath a new split must not remount it.
export function arrange(tree: Layout, width: number, height: number) {
  const panes: {id: string; box: Box}[] = [];
  const dividers: {split: Split; box: Box; size: number; min: number; max: number; at: number}[] = [];
  const bounds = {left: 0, top: 0, width: Math.max(width, minimum(tree, 'width')),
    height: Math.max(height, minimum(tree, 'height'))};
  function visit(node: Layout, box: Box) {
    if (typeof node === 'string') {
      panes.push({id: node, box});
      return;
    }
    const {axis, a, b} = node;
    const origin = axis === 'width' ? 'left' : 'top';
    const size = box[axis] - gap;
    const min = minimum(a, axis), max = size - minimum(b, axis);
    const at = Math.max(min, Math.min(max, Math.round(size * node.fraction)));
    const edge = box[origin] + at;
    dividers.push({split: node, size, min, max, at,
      box: {...box, [origin]: edge - 3, [axis]: gap + 6}});
    visit(a, {...box, [axis]: at});
    visit(b, {...box, [origin]: edge + gap, [axis]: size - at});
  }
  visit(tree, bounds);
  return {panes, dividers, bounds};
}
