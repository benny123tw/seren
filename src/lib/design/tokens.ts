export const radii = {
  control: "0.5rem",
  panel: "0.5rem",
  thumbnail: "0.5rem",
} as const;

export const motion = {
  quick: "120ms ease",
  steady: "180ms ease",
} as const;

export const palette = {
  ink: "#0b0a08",
  moss: "#24352d",
  brass: "#d6ae72",
  paper: "#fff8e7",
  muted: "#bdb3a1",
  ember: "#9d5745",
} as const;

export const spacing = {
  toolbar: "0.75rem",
  panel: "1rem",
  page: "clamp(1.5rem, 4vw, 4rem)",
} as const;

export const typography = {
  body: '"Avenir Next", "Segoe UI", ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, sans-serif',
} as const;
