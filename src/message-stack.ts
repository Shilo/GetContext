/**
 * Every message at the foot of the window (notices, the last commit, the
 * pull request just opened) goes into one stack, so two never overlap.
 * A component keeps its message's markup and logic, and this attachment
 * moves the element into the stack the shell renders.
 */
export const STACK_ID = 'message-stack';

export function inStack(node: HTMLElement): () => void {
  const move = () => {
    const stack = document.getElementById(STACK_ID);
    if (stack && node.isConnected && node.parentElement !== stack) stack.append(node);
  };
  move();
  // On a first render the shell may not be in the document yet.
  if (node.parentElement?.id !== STACK_ID) queueMicrotask(move);
  // When the component that owns the message goes away, Svelte removes only
  // the component's outer elements, which no longer hold this one.
  return () => node.remove();
}
