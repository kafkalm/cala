declare module '*.inline.svg' {
  const Svg: import('react').ComponentType<import('react').SVGProps<SVGSVGElement>>;
  export default Svg;
}
declare module '*.png' { const url:string; export default url; }
declare module '*.webp' { const url:string; export default url; }
declare module '*.svg' { const url:string; export default url; }
declare module '*.css' { const css:string; export default css; }

declare module 'cala:emoji' {
  type Locale = import('./i18n').Locale;
  export const icons: string;
  export const translations: Partial<Record<Locale, string>>;
  export const groups: Record<Locale, {order: number; message: string}[]>;
}
