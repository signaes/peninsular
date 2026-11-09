CREATE TABLE posts (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  title TEXT NOT NULL,
  body TEXT NOT NULL
);

INSERT INTO posts (title, body) VALUES
  ('Hello, world!', 'This is the first post.'),
  ('Second post', 'More content here.');
