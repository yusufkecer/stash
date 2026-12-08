import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { ErrorBoundary } from "@/components/ErrorBoundary";
import "@/styles/globals.css";
import { HubApp } from "./HubApp";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ErrorBoundary>
      <HubApp />
    </ErrorBoundary>
  </StrictMode>
);
