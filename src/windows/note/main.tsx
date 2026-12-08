import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { ErrorBoundary } from "@/components/ErrorBoundary";
import "@/styles/globals.css";
import { NoteApp } from "./NoteApp";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ErrorBoundary>
      <NoteApp />
    </ErrorBoundary>
  </StrictMode>
);
