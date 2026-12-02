export const converters = {
  "image-pdf": ["jpg", "jpeg", "png"],
  "word-pdf": ["doc", "docx"],
  "powerpoint-pdf": ["ppt", "pptx"],
  "pdf-jpg": ["pdf"],
  "pdf-word": ["pdf"],
  "pdf-powerpoint": ["pdf"],
} as const;

export type Converter = keyof typeof converters;
export type FileTool = "convert" | "compress";
export type DropTarget = "shelf" | FileTool;

export const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;
const extension = (path: string) => /\.([^.]+)$/.exec(fileName(path))?.[1].toLowerCase();
export const accepts = (converter: Converter, path: string) =>
  (converters[converter] as readonly (string | undefined)[]).includes(extension(path));
export const supported = (path: string) => (Object.keys(converters) as Converter[]).some(key => accepts(key, path));

export function eligible(target: DropTarget, paths: readonly string[]): boolean {
  return paths.length > 0 && (target !== "convert" || paths.some(supported));
}

export function routeDrop(target: DropTarget | undefined, paths: string[], routes: Record<DropTarget, (paths: string[]) => void>): void {
  if (target && eligible(target, paths)) routes[target](paths);
}
