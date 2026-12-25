// The page: a bar along the top, the rules at the left, the recording above the results at the
// right, and the status bar. Below 900 px wide, the panes are under each other.

import { createSignal, onCleanup } from "solid-js";
import { DropTarget } from "./components/Open.tsx";
import RecordingPane from "./components/Recording.tsx";
import ResultsPane from "./components/Results.tsx";
import RulesPane from "./components/Rules.tsx";
import Split from "./components/Split.tsx";
import StatusBar from "./components/StatusBar.tsx";
import TopBar from "./components/TopBar.tsx";
import { installShortcuts } from "./keyboard.ts";

export default function App() {
  onCleanup(installShortcuts());
  const [width, setWidth] = createSignal(46);
  const [height, setHeight] = createSignal(38);

  return (
    <div class="grid h-full grid-cols-[minmax(0,1fr)] grid-rows-[auto_minmax(0,1fr)_24px]">
      <TopBar />
      <main
        class="flex min-h-0 max-[900px]:flex-col max-[900px]:overflow-y-auto"
        style={{ "--width": `${width()}%`, "--height": `${height()}%` }}
      >
        <RulesPane />
        <Split vertical label="Width of the rules" value={width()} onChange={setWidth} />
        <div class="flex min-h-0 min-w-0 flex-1 flex-col max-[900px]:contents">
          <RecordingPane />
          <Split label="Height of the recording" value={height()} onChange={setHeight} />
          <ResultsPane />
        </div>
      </main>
      <StatusBar />
      <DropTarget />
    </div>
  );
}
