import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import "@/styles/globals.css";
import { NoteApp } from "./NoteApp";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <NoteApp />
  </StrictMode>
);
