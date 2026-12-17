'use strict';
const React = require('react');
const { Action, ActionPanel, Icon, Widget } = require('@raycast/api');

const API_URL = 'https://hn.algolia.com/api/v1/search?tags=front_page&hitsPerPage=12';

function toStory(hit) {
  const id = String(hit && hit.objectID ? hit.objectID : '');
  const commentsUrl = `https://news.ycombinator.com/item?id=${id}`;
  return {
    id,
    title: typeof hit.title === 'string' && hit.title.trim() ? hit.title.trim() : 'Untitled story',
    url: typeof hit.url === 'string' && hit.url ? hit.url : commentsUrl,
    commentsUrl,
    points: Number.isFinite(hit.points) ? hit.points : 0,
    comments: Number.isFinite(hit.num_comments) ? hit.num_comments : 0,
    author: typeof hit.author === 'string' ? hit.author : '',
  };
}

function TopStories() {
  const [stories, setStories] = React.useState([]);
  const [isLoading, setIsLoading] = React.useState(true);
  const [error, setError] = React.useState(null);

  const load = React.useCallback(async () => {
    setIsLoading(true);
    setError(null);
    try {
      const response = await fetch(API_URL);
      if (!response.ok) throw new Error(`Hacker News responded with ${response.status}`);
      const data = await response.json();
      const hits = Array.isArray(data && data.hits) ? data.hits : [];
      const next = hits
        .filter((hit) => hit && hit.objectID !== undefined && hit.objectID !== null)
        .slice(0, 12)
        .map(toStory);
      setStories(next);
    } catch (e) {
      setStories([]);
      setError(e && e.message ? e.message : 'Could not reach Hacker News');
    } finally {
      setIsLoading(false);
    }
  }, []);

  React.useEffect(() => {
    load();
  }, [load]);

  const cardActions = React.createElement(
    ActionPanel,
    null,
    React.createElement(Action.OpenInBrowser, {
      title: 'Open Hacker News',
      url: 'https://news.ycombinator.com',
    }),
    React.createElement(Action, {
      title: 'Reload Stories',
      icon: Icon.ArrowClockwise,
      onAction: load,
    }),
  );

  const emptyState = React.createElement(Widget.EmptyState, {
    title: error ? "Couldn't load stories" : 'No stories',
    subtitle: error ? 'Check your connection and reload' : 'The front page is empty right now',
  });

  const items = stories.map((story) =>
    React.createElement(Widget.List.Item, {
      key: story.id,
      id: story.id,
      title: story.title,
      subtitle: story.author ? `${story.author} · ${story.points} points` : `${story.points} points`,
      accessories: [
        { text: String(story.points), icon: Icon.ArrowUp, tooltip: 'Points' },
        { text: String(story.comments), icon: Icon.SpeechBubble, tooltip: 'Comments' },
      ],
      actions: React.createElement(
        ActionPanel,
        null,
        React.createElement(Action.OpenInBrowser, { title: 'Open Story', url: story.url }),
        React.createElement(Action.OpenInBrowser, { title: 'Open Comments', url: story.commentsUrl }),
        React.createElement(Action.CopyToClipboard, { title: 'Copy Title', content: story.title }),
        React.createElement(Action.CopyToClipboard, { title: 'Copy Link', content: story.url }),
      ),
    }),
  );

  return React.createElement(
    Widget.List,
    { isLoading, layout: Widget.List.Layout.Rows, actions: cardActions },
    emptyState,
    ...items,
  );
}

exports.default = TopStories;
