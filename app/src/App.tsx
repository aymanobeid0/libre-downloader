import { createHashRouter, Navigate, Outlet, RouterProvider } from "react-router";
import { AddDialog } from "./components/AddDialog";
import { Sidebar } from "./components/Sidebar";
import { StatusBar } from "./components/StatusBar";
import { TopBar } from "./components/TopBar";
import { useDaemonEvents } from "./lib/events";
import { DownloadsPage } from "./pages/DownloadsPage";
import { SettingsPage } from "./pages/SettingsPage";

function Shell() {
  useDaemonEvents();
  return (
    <div className="shell">
      <TopBar />
      <Sidebar />
      <main className="main">
        <Outlet />
      </main>
      <StatusBar />
      <AddDialog />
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
]);

export default function App() {
  return <RouterProvider router={router} />;
}
