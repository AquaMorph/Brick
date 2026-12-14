---
title: What is an opinionated program?
date: 2026-12-10
description: Brick calls itself an opinionated stop motion program. What are those opinions?
topics: [design]
---

With software there is always the temptation to feature creep. It's easy to say yes to everything and try to be accommodating to everyone. I did not build Brick to be this in fact very much the opposite. It has a designed workflow and that is the only workflow for this program. There is a good reason for this. With every additional way of using the program you introduce complexity. This complexity has two big costs the first is bugs. The more paths a user can go down the more likely you have a combination that causes an unforeseen issue. The second cost is speed. Limiting what is and can be done makes it much easier to fully optimize.

# Standard frame rates

Brick will only ever support industry standard frame rates. The default is 24 and I think most people should be using 24 on twos for stop motion animation. That being said I can see good reason to use 8, 12, 15, and 30 so they are supported as well.

# No video export

Rendering lowers the quality of the video and this should be done as few times as possible. Ideally you would export only RAW frames and have a single render from your video editor of choice. However, this is not possible for webcams and I understand not everyone has the storage or the compute for this kind of workflow.

# Not a DAW not a video editor

Brick will never be a good video editor or DAW. Programs designed to do these specific tasks will always be better. I will not be adding features like green screening or advanced audio editing capabilities.

# Bad choices are discouraged or not allowed

Not all camera settings are user adjustable. Ones that are actively harmful for stop motion are not available or automatically disabled when the camera is selected. The UI and UX encourages industry standards by default.

# Quality standard

## Performance is not optional

For the parts I consider core parts of the software I set aggressive performance targets. 100ms is what a human perceives as a fast response time in many key areas of the program this is the set performance target enforced with tests. If this is not possible to achieve a good technical explanation about why this is the case is required before the adjustment will be made. Some performance loss is acceptable if the feature it enables outweighs the performance hit.

## Data loss is not acceptable

Critical data will never be stored in RAM. RAM is for cache and performance optimization but key data is always stored on disk. Data is never deleted unless the user explicitly deletes the data. The program's data will survive crashes and unexpected shutdown of the host.

# Development opinions

If you are not interested in the development of this program you can probably just skip everything below this.

## Copyleft licenses are not free software

Free software should be yours to do what you want with it fully. Want to take the code, add features to the software and sell it as a closed source program without giving back? That's your choice. Copyleft libraries are explicitly banned from this project. I do not want restrictive licensing terms applied to Brick. Part of the explicit goal of copyleft software is to force a world view on consumers of their software. I want nothing to do with this and life is simpler blocking these kinds of people.

## You are responsible for your code

I banned commits that are coauthored by AI tools. This does not mean I am discouraging use of those tools. At this point I think you are doing yourself a great disservice by not using them. AI is a tool and I expect you to use it as one when submitting Pull Requests. You are responsible for what you submit and the AI has no responsibility. If you submit a PR I expect you to fully understand the change and to have tested it. If you are being a meat puppet for your AI model of choice I will warn you and if it continues block you from the project. If I wanted to talk to an AI I would use my own harness.

## Requirements are enforced with tests

If a requirement of the program is added there should be a test that enforces this requirement. Anything that can be programmatically checked and reported to a user with readable error message should be. This makes development easier for both humans and saves AI resources.

## AI forward

Brick fully embraces AI driven development. It is a key part of the architecture of the program. A lot of care was put into setting up the code base to get great results from AI harnesses. If you are anti-AI and unable to be pluralist about it you are not welcome here. Likewise Brick does not support slop either. Slop exists from laziness and not caring about the end result. All AI output has to be evaluated and should be up to or better than what a human with taste would create. Brick is not vibecoded the outputs must be looked at to make improvements to the guardrails.

I am fully optimistic about the current revolution we are living in. Change brings uncertainty which can be scary and displacing. It also gives the opportunity to think about how things can be done better. The cost of developing high quality software has never been lower. The technology enables people without the time or technical skills to do things that previously would have taken a team of full time software developers. There will be many bad uses of this and they will be fixated on because human nature is to focus on negativity. I choose instead to focus on the good the majority of people will do with the technology.

If you are non technical but have a fantastic idea of something you want to contribute to this project, I am all for it. I put enough guardrails in place you should be able to get to a decent place that I can help you get it across the finish line. I have watched other open source projects grow and improve at a much faster rate thanks to AI enabling people with good ideas to implement them. I don't expect you to be deep into the weeds from a technical level to land a Pull Request. I expect you to have tested and thought about your solution and to push it to be the best it can be before opening a Pull Request. I will ensure it's good from a technical level before accepting it and will be happy to work with you to get it there.
