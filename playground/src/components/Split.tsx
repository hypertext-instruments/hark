/** The line between two panes, which moves by mouse, touch or arrow keys. */
export default function Split(props: {
  vertical?: boolean;
  label: string;
  /** Its place, in percent of the element around it. */
  value: number;
  onChange: (value: number) => void;
}) {
  const move = (to: number) => props.onChange(Math.min(Math.max(to, 15), 85));

  function onPointerMove(event: PointerEvent & { currentTarget: HTMLElement }) {
    const line = event.currentTarget;
    if (!line.hasPointerCapture(event.pointerId)) return;
    const { left, top, width, height } = line.parentElement!.getBoundingClientRect();
    const { clientX, clientY } = event;
    move(props.vertical ? ((clientX - left) / width) * 100 : ((clientY - top) / height) * 100);
  }

  function onKeyDown(event: KeyboardEvent) {
    const step = { ArrowLeft: -2, ArrowUp: -2, ArrowRight: 2, ArrowDown: 2 }[event.key];
    if (step === undefined) return;
    event.preventDefault();
    move(props.value + step);
  }

  return (
    <div
      role="separator"
      tabIndex={0}
      aria-label={props.label}
      aria-orientation={props.vertical ? "vertical" : "horizontal"}
      aria-valuenow={Math.round(props.value)}
      data-hint={`${props.label} · drag, or use the arrow keys`}
      class="relative z-10 shrink-0 touch-none bg-line transition-colors after:absolute hover:bg-ink-4 focus-visible:bg-focus active:bg-ink-4 max-[900px]:hidden"
      classList={{
        "w-px cursor-col-resize after:-inset-x-1 after:inset-y-0": props.vertical,
        "h-px cursor-row-resize after:inset-x-0 after:-inset-y-1": !props.vertical,
      }}
      onPointerDown={(event) => {
        event.preventDefault();
        event.currentTarget.setPointerCapture(event.pointerId);
      }}
      onPointerMove={onPointerMove}
      onKeyDown={onKeyDown}
    />
  );
}
