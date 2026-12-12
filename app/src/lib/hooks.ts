import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "./api";
import { DOWNLOADS_KEY } from "./events";
import type { Download } from "./types";

export function useDownloads() {
  return useQuery({ queryKey: DOWNLOADS_KEY, queryFn: api.list, retry: true, retryDelay: 1000 });
}

/** Run an API call, then put the returned download into the cached list. */
export function useDownloadAction<A>(fn: (arg: A) => Promise<Download | void>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: fn,
    onSuccess: (d) => {
      if (d) qc.setQueryData<Download[]>(DOWNLOADS_KEY, (l) => l?.map((x) => (x.id === d.id ? d : x)));
      else qc.invalidateQueries({ queryKey: DOWNLOADS_KEY });
    },
  });
}
