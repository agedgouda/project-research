<template>
  <article class="about">
    <img src="/logo.png" alt="KI Labs" class="about-logo" />
    <h1>About Research Project</h1>
    <p>
      Research Project is a small, private research tool. It reads public posts and comments
      on a short list of subreddits, looks for ones about the research topics it is set up
      for, and writes a short anonymous summary of each relevant one. The summaries are
      grouped into themes and counted by week so trends can be seen over time.
    </p>

    <h2>How it uses Reddit</h2>
    <ul>
      <li>It only reads. It never posts, comments, votes, sends messages or changes anything on Reddit.</li>
      <li>It reads public subreddits only, through Reddit's official API. It acts only as its own account and never signs in for anyone else.</li>
      <li>It checks each subreddit's newest posts and comments about every 20 minutes and stays within Reddit's rate limits.</li>
      <li>It is not used to advertise, sell, contact people or train AI models.</li>
    </ul>

    <h2>Food inspection data</h2>
    <p>
      Some summaries use food inspection data published by Montgomery County, Maryland, modified
      from its original source. The County makes no promises about the data or this site, and is
      not involved in it. The data may change or be removed, and is used at your own risk. See the
      <a href="https://data.montgomerycountymd.gov/terms-of-use">County's terms of use</a>.
    </p>

    <h2>What it keeps</h2>
    <ul>
      <li>A short summary written in its own words, the subreddit name, and the hour the post was made.</li>
      <li>A one-way hash of each post's id, so the same post is not read twice. The id itself is not kept.</li>
    </ul>

    <h2>What it does not keep</h2>
    <ul>
      <li>Usernames, profiles or any other details about the people who wrote the posts.</li>
      <li>The original post or comment text. It is held in memory only while it is summarised, then discarded.</li>
      <li>Links back to individual posts.</li>
    </ul>

    <h2>Who can see it</h2>
    <p>
      The summaries are visible only to the research team, behind a sign-in. Nothing is
      published, shared with others or sold.
    </p>

    <h2>Removal</h2>
    <p>
      Because no usernames or post ids are stored, a summary cannot be traced back to a
      person or a post. Posts that are deleted before they are read are never seen.
    </p>
  </article>
</template>
