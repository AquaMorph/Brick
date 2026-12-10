---
title: "{{ replace .File.ContentBaseName "-" " " | title }}"
date: {{ .Date }}
description: ""
# A screenshot from assets/screenshots, by name, for the post's card.
cover: ""
topics: []
draft: true
---

Write the post here. Show the program with a screenshot:

{{ "{{< screenshot name=\"animation\" alt=\"What the screenshot shows\" >}}" }}
