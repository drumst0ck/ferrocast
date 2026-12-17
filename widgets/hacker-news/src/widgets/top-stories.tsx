import { Action, ActionPanel, Icon, Widget } from "@raycast/api";
import { useCallback, useEffect, useState } from "react";

const API_URL = "https://hn.algolia.com/api/v1/search?tags=front_page&hitsPerPage=12";

type Story = {
  id: string;
  title: string;
  url: string;
  commentsUrl: string;
  points: number;
  comments: number;
  author: string;
};

type Hit = {
  objectID?: string | number;
  title?: unknown;
  url?: unknown;
  points?: unknown;
  num_comments?: unknown;
  author?: unknown;
};

function toStory(hit: Hit): Story {
  const id = String(hit.objectID ?? "");
  const commentsUrl = `https://news.ycombinator.com/item?id=${id}`;
  return {
    id,
    title: typeof hit.title === "string" && hit.title.trim() ? hit.title.trim() : "Untitled story",
    url: typeof hit.url === "string" && hit.url ? hit.url : commentsUrl,
    commentsUrl,
    points: typeof hit.points === "number" && Number.isFinite(hit.points) ? hit.points : 0,
    comments: typeof hit.num_comments === "number" && Number.isFinite(hit.num_comments) ? hit.num_comments : 0,
    author: typeof hit.author === "string" ? hit.author : "",
  };
}

export default function TopStories() {
  const [stories, setStories] = useState<Story[]>([]);
  const [isLoading, setIsLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setIsLoading(true);
    setError(null);
    try {
      const response = await fetch(API_URL);
      if (!response.ok) throw new Error(`Hacker News responded with ${response.status}`);
      const data = (await response.json()) as { hits?: Hit[] };
      const hits = Array.isArray(data && data.hits) ? data.hits : [];
      const next = hits
        .filter((hit) => hit && hit.objectID !== undefined && hit.objectID !== null)
        .slice(0, 12)
        .map(toStory);
      setStories(next);
    } catch (e) {
      setStories([]);
      setError(e instanceof Error ? e.message : "Could not reach Hacker News");
    } finally {
      setIsLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  return (
    <Widget.List
      isLoading={isLoading}
      layout={Widget.List.Layout.Rows}
      actions={
        <ActionPanel>
          <Action.OpenInBrowser title="Open Hacker News" url="https://news.ycombinator.com" />
          <Action title="Reload Stories" icon={Icon.ArrowClockwise} onAction={load} />
        </ActionPanel>
      }
    >
      <Widget.EmptyState
        title={error ? "Couldn't load stories" : "No stories"}
        subtitle={error ? "Check your connection and reload" : "The front page is empty right now"}
      />
      {stories.map((story) => (
        <Widget.List.Item
          key={story.id}
          id={story.id}
          title={story.title}
          subtitle={story.author ? `${story.author} · ${story.points} points` : `${story.points} points`}
          accessories={[
            { text: String(story.points), icon: Icon.ArrowUp, tooltip: "Points" },
            { text: String(story.comments), icon: Icon.SpeechBubble, tooltip: "Comments" },
          ]}
          actions={
            <ActionPanel>
              <Action.OpenInBrowser title="Open Story" url={story.url} />
              <Action.OpenInBrowser title="Open Comments" url={story.commentsUrl} />
              <Action.CopyToClipboard title="Copy Title" content={story.title} />
              <Action.CopyToClipboard title="Copy Link" content={story.url} />
            </ActionPanel>
          }
        />
      ))}
    </Widget.List>
  );
}
