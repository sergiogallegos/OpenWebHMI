import type { ReactNode } from "react";
import "./demo-home.css";

export function DemoHome({ children }: { children?: ReactNode }) {
  return (
    <a
      className="demo-home"
      href={location.protocol === "file:" ? "https://openwebhmi.com/" : "/"}
      aria-label="Back to OpenWebHMI"
      title="Back to OpenWebHMI"
    >
      {children ?? (
        <svg
          width="24"
          height="24"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.8"
          strokeLinejoin="round"
          strokeLinecap="round"
          aria-hidden="true"
        >
          <path d="m2 11 10-9 10 9M5 9v12h5v-7h4v7h5V9" />
        </svg>
      )}
    </a>
  );
}
