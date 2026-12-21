import esbuild from "esbuild";

const res = esbuild.buildSync({
  entryPoints: ["src/components/ui/ExpressiveShape.tsx"],
  bundle: true,
  platform: "node",
  format: "cjs",
  external: ["react", "react/jsx-runtime", "framer-motion", "../../lib/motion"],
  write: false,
});

const mod = { exports: {} };
const fn = new Function("require", "module", "exports", res.outputFiles[0].text);
fn(() => ({}), mod, mod.exports);

const result = mod.exports.verifyExpressiveShapes();
for (const d of result.details) {
  const status = d.ok ? "OK" : "FAIL";
  console.log(
    `${d.name.padEnd(10)} K=${d.vertices} coords=[${d.minCoord.toFixed(2)}, ${d.maxCoord.toFixed(2)}] r=[${d.rMin.toFixed(2)}, ${d.rMax.toFixed(2)}] ${status}`,
  );
}
if (!result.ok) {
  console.error("ExpressiveShape verification failed.");
  process.exit(1);
}
