import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { ErrorBoundary } from "@/components/ErrorBoundary";
import "@/styles/globals.css";
import { RailApp } from "./RailApp";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ErrorBoundary>
      <RailApp />
    </ErrorBoundary>
  </StrictMode>
);
