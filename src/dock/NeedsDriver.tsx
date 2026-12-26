import type { ReactNode } from "react";
import { Stack } from "../ui/controls";

/** Was die Karte koennte, der Kernel-Treiber aber nicht anbietet */
export function NeedsDriver({ children, show }: { children: ReactNode; show: boolean }) {
  return (
    <Stack title={show ? "Nur mit SbAe9-Drv" : undefined} style={show ? { opacity: 0.75 } : undefined}>
      {children}
    </Stack>
  );
}
