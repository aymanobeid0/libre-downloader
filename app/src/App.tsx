import { createHashRouter, Navigate, Outlet, RouterProvider, useLocation } from "react-router";
import { AddDialog } from "./components/AddDialog";
import { NavBar } from "./components/NavBar";
import { StatusBar } from "./components/StatusBar";
import { TopBar } from "./components/TopBar";
import { DeleteDialog } from "./components/DeleteDialog";
import { ServiceDown } from "./components/ServiceDown";
import { Toaster } from "./components/Toaster";
import { UpdateBanner } from "./components/UpdateBanner";
import { useDaemonEvents } from "./lib/events";
import { DownloadsPage } from "./pages/DownloadsPage";
import { SettingsPage } from "./pages/SettingsPage";
import { DownloadWindow } from "./pages/DownloadWindow";

function Shell() {
  useDaemonEvents();
  const { pathname } = useLocation();
  return (
    <div className="shell">
      <TopBar />
      <NavBar />
      <UpdateBanner />
      <main className="main">
        <ServiceDown />
        {/* Keyed by page so each page fades in. */}
        <div className="page-anim" key={pathname}>
          <Outlet />
        </div>
      </main>
      <StatusBar />
      <AddDialog />
      <DeleteDialog />
      <Toaster />
    </div>
  );
}

const router = createHashRouter([
  {
    element: <Shell />,
    children: [
      { index: true, element: <Navigate to="/d/all" replace /> },
      { path: "/d/:filter", element: <DownloadsPage /> },
      { path: "/settings", element: <SettingsPage /> },
    ],
  },
  // A window of its own for one download (no shell around it).
  { path: "/download/:id", element: <DownloadWindow /> },
]);

export default function App() {
  return <RouterProvider router={router} />;
}
