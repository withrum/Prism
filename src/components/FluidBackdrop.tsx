export function FluidBackdrop() {
  return (
    <div className="fluid-backdrop pointer-events-none absolute inset-0 overflow-hidden rounded-sheet" aria-hidden="true">
      <div className="fluid-blob fluid-blob-1" />
      <div className="fluid-blob fluid-blob-2" />
      <div className="fluid-blob fluid-blob-3" />
    </div>
  );
}
