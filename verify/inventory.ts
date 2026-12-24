// lists everything public in the installed brepjs type definitions
import ts from "typescript";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

/**
 * `value` and `type` are exports, and `member` is a method or property
 * `options` is a settings object, named with all its settings so that a new one changes the name
 */
export type Kind = "value" | "type" | "member" | "options";
export type Item = { name: string; kind: Kind; module: string; paths: string[] };

const root = fileURLToPath(new URL("node_modules/brepjs/", import.meta.url));

/** Owners whose members get no rows of their own, with the reason */
export const SKIPPED_OWNERS: Record<string, string> = {
  BrepkitAdapter: "internal wrapper around a WebAssembly kernel",
  OcctWasmAdapter: "internal wrapper around a WebAssembly kernel",
  KernelAdapter: "contract for swapping WebAssembly kernels",
  BrepkitHandle: "raw WebAssembly handle",
  OcctWasmHandle: "raw WebAssembly handle",
  OcctKernelOwner: "raw WebAssembly handle",
  OcctKernelWasm: "raw WebAssembly bindings",
  OcctWasmModule: "raw WebAssembly bindings",
  VoxelEngine: "contract for swapping WebAssembly voxel engines",
  VoxelRepairResult: "raw WebAssembly handle",
  CurveLike: "raw WebAssembly handle",
  PendingTask: "entry in the queue of a JavaScript worker",
  DrawingInterface: "contract of Blueprint, CompoundBlueprint and Blueprints, which have rows",
  GenericSketcher: "contract of BaseSketcher2d and its users, which have rows",
  SketchInterface: "contract of Sketch, CompoundSketch and Sketches, which have rows",
  DrawingLike: "contract of Drawing, which has rows",
};
const skipped = (owner: string) => owner in SKIPPED_OWNERS || /^Kernel[A-Z]\w*Ops$|^KernelCore$|Capability$/.test(owner);
/** Frees WebAssembly memory, which every shape type repeats */
const LIFETIME = new Set(["delete", "onDispose", "dispose", "disposed", "wrapped", "raw"]);
/** Names of the types that hold settings, for a call or for one item of a list */
const SETTINGS = /.(Options|Params|Config|Entry|Part|Step|Row|FilletRadius|BoundaryEdge)$|^(ExtrusionProfile|FilletCorner|IKTarget|MateEntity|NurbsSurfaceInput)$/;
/** Other types that calls accept, which hold no settings. A type that is not here must be sorted first, so none goes missing */
const DATA = new Set(`
  ArcSegment BezierSegment BlueprintLike BoundingBox2d Camera ComposedTransform Contour Corner DrawingLike EllipseArcSegment
  FaceFinderFn JointAxis KernelAdapter KernelHandle LatticeBounds LineSegment MatrixTransform Plane ScalarFieldHandle SdfBounds
  SdfHandle ShapeFinder SketchInterface SkPoint2D VoxelEngine VoxelFieldHandle VoxelMeshInput WrappedMarker

  AssemblyNode DerivedFaceRef EdgeMesh EdgeRef Err GeometricHint InstancedShape Joint LODMesh ModelHistory MultiLODMesh Ok
  OperationRegistry Params SerializedHistory ShapeEvolution ShapeMesh ShapeRef VertexRef

  BatchOperation KernelTier PendingTask TaskQueue WorkerOperation WorkerRequest WorkerResponse
`.split(/\s+/));
/** The parts of a CSG tree, which functions with rows of their own make */
const TREE = /.(Node|Expr)$/;

export function readInventory(): { version: string; items: Item[] } {
  const manifest = JSON.parse(readFileSync(`${root}package.json`, "utf8"));
  const entries = Object.entries<any>(manifest.exports)
    .filter(([, target]) => target.import?.types)
    .map(([path, target]) => [path, root + target.import.types.slice(2)] as const);
  if (entries.length === 0) throw new Error("brepjs has no typed export paths");
  const program = ts.createProgram(entries.map(([, file]) => file), {
    module: ts.ModuleKind.NodeNext, target: ts.ScriptTarget.ESNext, skipLibCheck: true, strict: true,
  });
  const checker = program.getTypeChecker();

  const target = (symbol: ts.Symbol) => symbol.flags & ts.SymbolFlags.Alias ? checker.getAliasedSymbol(symbol) : symbol;
  const file = (symbol: ts.Symbol) => symbol.declarations?.[0]?.getSourceFile().fileName ?? "";
  const ours = (symbol: ts.Symbol) => file(symbol).includes("/node_modules/brepjs/dist/");
  const module = (symbol: ts.Symbol) => file(symbol).replace(/.*\/dist\//, "").replace(/\.d\.ts$/, "");
  const isValue = (symbol: ts.Symbol) => (symbol.flags & ts.SymbolFlags.Value) !== 0;
  const isHidden = (symbol: ts.Symbol) => symbol.declarations!.some((declaration) =>
    (ts.getCombinedModifierFlags(declaration) & (ts.ModifierFlags.Private | ts.ModifierFlags.Protected)) !== 0);
  const isPublic = (symbol: ts.Symbol) =>
    ours(symbol) && !/^_|^#|^prototype$/.test(symbol.name) && !LIFETIME.has(symbol.name) && !isHidden(symbol) &&
    !symbol.getJsDocTags().some((tag) => tag.name === "internal");

  const items = new Map<string, { name: string; kind: Kind; modules: string[]; paths: string[] }>();
  const exportName = new Map<ts.Symbol, string>();
  const add = (name: string, kind: Kind, symbol: ts.Symbol, path: string) => {
    const known = items.get(name);
    if (!known) items.set(name, { name, kind, modules: [module(symbol)], paths: [path] });
    else {
      if (known.kind !== kind) throw new Error(`${name} is both a ${known.kind} and a ${kind}`);
      // fuseAll and cutAll are different functions on different export paths, so the row names both modules
      if (!known.modules.includes(module(symbol))) known.modules.push(module(symbol));
      if (!known.paths.includes(path)) known.paths.push(path);
    }
  };

  const settings = new Map<string, { names: Set<string>; module: string; paths: string[] }>();
  /** Notes the settings that a call or constructor accepts */
  const addOptions = (call: string, type: ts.Type, path: string) => {
    if (skipped(call)) return;
    for (const signature of [...type.getCallSignatures(), ...type.getConstructSignatures()]) {
      for (const parameter of signature.parameters) {
        const argument = parameter.name.startsWith("__") ? "options" : parameter.name;
        visitOption(`${call}(${argument})`, checker.getTypeOfSymbol(parameter), path);
      }
    }
  };
  const visitOption = (place: string, given: ts.Type, path: string, seen: ts.Type[] = []): void => {
    const type = checker.getNonNullableType(given);
    if (seen.includes(type)) return;
    const outer = [...seen, type];
    if (type.isUnion() || (type.isIntersection() && !type.aliasSymbol)) {
      type.types.forEach((part) => visitOption(place, part, path, outer));
      return;
    }
    if (checker.isArrayType(type) || checker.isTupleType(type)) {
      checker.getTypeArguments(type as ts.TypeReference).forEach((item) => visitOption(place, item, path, outer));
      return;
    }
    const symbol = type.aliasSymbol ?? type.symbol;
    if (!symbol || !ours(symbol) || type.getCallSignatures().length > 0) return;
    const named = symbol.name !== "__type";
    if (named && !SETTINGS.test(symbol.name)) {
      const settled = (symbol.flags & ts.SymbolFlags.Class) !== 0 || DATA.has(symbol.name) || TREE.test(symbol.name);
      if (!settled && type.getProperties().some(isPublic)) throw new Error(`${place} accepts ${symbol.name}: add it to SETTINGS or DATA in inventory.ts`);
      return;
    }
    // a private type can share its name with an exported one, so it goes by the place that uses it
    const owner = !named || (exportName.get(symbol) ?? "") === "" ? place : symbol.name;
    const properties = type.getProperties().filter(isPublic);
    const names = properties.map((property) => property.name);
    if (names.length === 0) return;
    const known = settings.get(owner) ?? { names: new Set(), module: module(symbol), paths: [] };
    names.forEach((name) => known.names.add(name));
    if (!known.paths.includes(path)) known.paths.push(path);
    settings.set(owner, known);
    for (const property of properties) {
      visitOption(`${owner}.${property.name}`, checker.getTypeOfSymbol(property), path, outer);
    }
  };

  const exports: { name: string; symbol: ts.Symbol; path: string }[] = [];
  for (const [path, source] of entries) {
    const entry = checker.getSymbolAtLocation(program.getSourceFile(source)!);
    if (!entry) throw new Error(`${path} exports nothing`);
    for (const symbol of checker.getExportsOfModule(entry)) exports.push({ name: symbol.name, symbol: target(symbol), path });
  }
  for (const { name, symbol, path } of exports) {
    add(name, isValue(symbol) ? "value" : "type", symbol, path);
    if (!exportName.has(symbol)) exportName.set(symbol, name);
  }
  const addMembers = (name: string, symbol: ts.Symbol, path: string) => {
    const isClass = (symbol.flags & ts.SymbolFlags.Class) !== 0;
    if (skipped(name) || (!isClass && !(symbol.flags & (ts.SymbolFlags.Interface | ts.SymbolFlags.TypeAlias)))) return;
    const members = checker.getDeclaredTypeOfSymbol(symbol).getProperties().filter(isPublic);
    const statics = isClass ? [...(symbol.exports?.values() ?? [])].filter(isPublic) : [];
    for (const member of [...members, ...statics]) {
      const type = checker.getNonNullableType(checker.getTypeOfSymbol(member));
      if (!isClass && (type.getCallSignatures().length === 0 || /(Options|Params|Config)$/.test(name))) continue;
      // an inherited method behaves the same everywhere, so only the owner that declares it gets the row
      const declared = (member as ts.Symbol & { parent?: ts.Symbol }).parent;
      const owner = (declared && exportName.get(declared)) ?? name;
      if (skipped(owner)) continue;
      add(`${owner}.${member.name}`, "member", member, path);
      addOptions(`${owner}.${member.name}`, type, path);
    }
  };
  for (const { name, symbol, path } of exports) {
    if (isValue(symbol)) addOptions(name, checker.getTypeOfSymbol(symbol), path);
    if (!(symbol.flags & ts.SymbolFlags.ValueModule)) {
      addMembers(name, symbol, path);
      continue;
    }
    // namespaces such as `booleans` mostly repeat exports, and `csg` has functions of its own
    for (const inner of checker.getExportsOfModule(symbol)) {
      const actual = target(inner);
      if (exportName.has(actual)) continue;
      add(`${name}.${inner.name}`, isValue(actual) ? "member" : "type", actual, path);
      if (isValue(actual)) addOptions(`${name}.${inner.name}`, checker.getTypeOfSymbol(actual), path);
      addMembers(`${name}.${inner.name}`, actual, path);
    }
  }
  const options = [...settings].map(([owner, { names, ...rest }]): Item => ({ ...rest, name: `${owner}{${[...names].sort().join(" ")}}`, kind: "options" }));
  return {
    version: manifest.version,
    items: [...items.values()].map(({ modules, ...item }): Item => ({ ...item, module: modules.join(" ") })).concat(options)
      .sort((a, b) => a.module < b.module ? -1 : a.module > b.module ? 1 : a.name < b.name ? -1 : a.name > b.name ? 1 : 0),
  };
}

/** One line per item, for the copy in docs/ that people read */
export function printInventory({ version, items }: ReturnType<typeof readInventory>): string {
  const lines = items.map((item) => [item.name, item.kind, item.module, item.paths.map((p) => p === "." ? "brepjs" : `brepjs${p.slice(1)}`).join(" ")].join("\t"));
  return `# public API of brepjs ${version}, written by blood run tests.main -- parity\nname\tkind\tmodule\texport paths\n${lines.join("\n")}\n`;
}
