// Copyright 2020 - developers of the `grammers` project.
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// https://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or https://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

use grammers_tl_types as tl;
use tracing::info;

use super::defs::{Gap, Key, NO_PTS, NO_SEQ, PtsInfo, UpdatesLike};

// > The `updateShortMessage`, `updateShortSentMessage` and `updateShortChatMessage` constructors
// > [...] should be transformed to `updateShort` upon receiving.
//
// We don't use `updateShort` because it's fairly limitting. `updatesCombined` is big enough to
// contain all updates inside, and sticking to a single type (and not enum) simplifies things.
//
// This module's job is just converting the various updates types into `updatesCombined`.
// It also converts updates into their corresponding `PtsInfo`.

fn updates(updates: tl::types::Updates) -> tl::types::UpdatesCombined {
    tl::types::UpdatesCombined {
        updates: updates.updates,
        users: updates.users,
        chats: updates.chats,
        date: updates.date,
        seq_start: updates.seq,
        seq: updates.seq,
    }
}

fn update_short(short: tl::types::UpdateShort) -> tl::types::UpdatesCombined {
    tl::types::UpdatesCombined {
        updates: vec![short.update],
        users: Vec::new(),
        chats: Vec::new(),
        date: short.date,
        seq_start: NO_SEQ,
        seq: NO_SEQ,
    }
}

fn update_short_message(short: tl::types::UpdateShortMessage) -> tl::types::UpdatesCombined {
    update_short(tl::types::UpdateShort {
        update: tl::types::UpdateNewMessage {
            message: tl::types::Message {
                out: short.out,
                mentioned: short.mentioned,
                media_unread: short.media_unread,
                silent: short.silent,
                post: false,
                from_scheduled: false,
                legacy: false,
                edit_hide: false,
                pinned: false,
                noforwards: false,
                invert_media: false,
                video_processing_pending: false,
                paid_suggested_post_stars: false,
                reactions: None,
                id: short.id,
                from_id: None,
                from_rank: None,
                from_boosts_applied: None,
                peer_id: tl::types::PeerUser {
                    user_id: short.user_id,
                }
                .into(),
                saved_peer_id: None,
                fwd_from: short.fwd_from.map(|header| *header),
                via_bot_id: short.via_bot_id,
                reply_to: short.reply_to.map(|header| *header),
                date: short.date,
                message: short.message,
                media: None,
                reply_markup: None,
                entities: short.entities,
                views: None,
                forwards: None,
                replies: None,
                edit_date: None,
                post_author: None,
                grouped_id: None,
                restriction_reason: None,
                ttl_period: short.ttl_period,
                quick_reply_shortcut_id: None,
                offline: false,
                via_business_bot_id: None,
                guestchat_via_from: None,
                effect: None,
                factcheck: None,
                report_delivery_until_date: None,
                paid_message_stars: None,
                paid_suggested_post_ton: false,
                suggested_post: None,
                schedule_repeat_period: None,
                summary_from_language: None,
                rich_message: None,
            }
            .into(),
            pts: short.pts,
            pts_count: short.pts_count,
        }
        .into(),
        date: short.date,
    })
}

fn update_short_chat_message(
    short: tl::types::UpdateShortChatMessage,
) -> tl::types::UpdatesCombined {
    update_short(tl::types::UpdateShort {
        update: tl::types::UpdateNewMessage {
            message: tl::types::Message {
                out: short.out,
                mentioned: short.mentioned,
                media_unread: short.media_unread,
                silent: short.silent,
                post: false,
                from_scheduled: false,
                legacy: false,
                edit_hide: false,
                pinned: false,
                noforwards: false,
                invert_media: false,
                video_processing_pending: false,
                paid_suggested_post_stars: false,
                reactions: None,
                id: short.id,
                from_id: Some(
                    tl::types::PeerUser {
                        user_id: short.from_id,
                    }
                    .into(),
                ),
                from_boosts_applied: None,
                from_rank: None,
                peer_id: tl::types::PeerChat {
                    chat_id: short.chat_id,
                }
                .into(),
                saved_peer_id: None,
                fwd_from: short.fwd_from.map(|header| *header),
                via_bot_id: short.via_bot_id,
                reply_to: short.reply_to.map(|header| *header),
                date: short.date,
                message: short.message,
                media: None,
                reply_markup: None,
                entities: short.entities,
                views: None,
                forwards: None,
                replies: None,
                edit_date: None,
                post_author: None,
                grouped_id: None,
                restriction_reason: None,
                ttl_period: short.ttl_period,
                quick_reply_shortcut_id: None,
                offline: false,
                via_business_bot_id: None,
                guestchat_via_from: None,
                effect: None,
                factcheck: None,
                report_delivery_until_date: None,
                paid_message_stars: None,
                paid_suggested_post_ton: false,
                suggested_post: None,
                schedule_repeat_period: None,
                summary_from_language: None,
                rich_message: None,
            }
            .into(),
            pts: short.pts,
            pts_count: short.pts_count,
        }
        .into(),
        date: short.date,
    })
}

fn update_short_sent_message(
    short: tl::types::UpdateShortSentMessage,
) -> tl::types::UpdatesCombined {
    update_short(tl::types::UpdateShort {
        update: tl::types::UpdateNewMessage {
            message: tl::types::MessageEmpty {
                id: short.id,
                peer_id: None,
            }
            .into(),
            pts: short.pts,
            pts_count: short.pts_count,
        }
        .into(),
        date: short.date,
    })
}

fn adapt_updates(updates: tl::enums::Updates) -> Result<tl::types::UpdatesCombined, Gap> {
    Ok(match updates {
        // > `updatesTooLong` indicates that there are too many events pending to be pushed
        // > to the client, so one needs to fetch them manually.
        tl::enums::Updates::TooLong => {
            info!("received updatesTooLong, treating as gap");
            return Err(Gap);
        }
        // > `updateShortMessage`, `updateShortSentMessage` and `updateShortChatMessage` [...]
        // > should be transformed to `updateShort` upon receiving.
        tl::enums::Updates::UpdateShortMessage(short) => {
            // > Incomplete update: the client is missing data about a chat/user from one of
            // > the shortened constructors, such as `updateShortChatMessage`, etc.
            //
            // The check for missing hashes is done elsewhere to avoid doing the same work twice.
            // This "only" needs to be done for "short messages", to get the private chat (user)
            // where the message occured. Anywhere else, Telegram should send information
            // about the chat so that [min constructors][0] can be used.
            //
            // [0]: https://core.telegram.org/api/min
            update_short_message(short)
        }
        tl::enums::Updates::UpdateShortChatMessage(short) => {
            // No need to check for chats here. Small group chats do not require an access
            // hash, and min constructors can be used to access the user.
            update_short_chat_message(short)
        }
        // > `updateShort` […] have lower priority and are broadcast to a large number of users.
        //
        // There *shouldn't* be updates mentioning peers we're unaware of here.
        //
        // If later it turns out these can happen, the code will need to be updated to
        // consider chats missing here a gap as well.
        tl::enums::Updates::UpdateShort(short) => update_short(short),
        // > [the] `seq` attribute, which indicates the remote `Updates` state after the
        // > generation of the `Updates`, and `seq_start` indicates the remote `Updates` state
        // > after the first of the `Updates` in the packet is generated
        tl::enums::Updates::Combined(combined) => combined,
        // > [the] `seq_start` attribute is omitted, because it is assumed that it is always
        // > equal to `seq`.
        tl::enums::Updates::Updates(updates) => self::updates(updates),
        // Even though we lack fields like the message text, it still needs to be handled, so
        // that the `pts` can be kept consistent.
        tl::enums::Updates::UpdateShortSentMessage(short) => update_short_sent_message(short),
    })
}

pub(super) fn adapt(updates: UpdatesLike) -> Result<tl::types::UpdatesCombined, Gap> {
    match updates {
        UpdatesLike::Updates(updates) => adapt_updates(updates),
        UpdatesLike::ShortSentMessage { request, update } => {
            let request = *request;
            Ok(update_short(tl::types::UpdateShort {
                update: tl::types::UpdateNewMessage {
                    message: tl::types::Message {
                        out: update.out,
                        mentioned: false,
                        media_unread: false,
                        silent: request.silent,
                        post: false,
                        from_scheduled: false,
                        legacy: false,
                        edit_hide: false,
                        pinned: false,
                        noforwards: request.noforwards,
                        invert_media: request.invert_media,
                        offline: false,
                        video_processing_pending: false,
                        paid_suggested_post_stars: false,
                        paid_suggested_post_ton: false,
                        id: update.id,
                        from_id: request.send_as.as_ref().map(peer_from_input_peer),
                        from_boosts_applied: None,
                        from_rank: None,
                        peer_id: peer_from_input_peer(&request.peer),
                        saved_peer_id: None,
                        fwd_from: None,
                        via_bot_id: None,
                        via_business_bot_id: None,
                        guestchat_via_from: None,
                        reply_to: request.reply_to.and_then(|r| match r {
                            tl::enums::InputReplyTo::Message(i) => {
                                Some(tl::enums::MessageReplyHeader::Header(
                                    tl::types::MessageReplyHeader {
                                        reply_to_scheduled: false,
                                        forum_topic: false,
                                        quote: i.quote_offset.is_some(),
                                        reply_to_ephemeral: false,
                                        reply_to_msg_id: Some(i.reply_to_msg_id),
                                        reply_to_peer_id: i
                                            .reply_to_peer_id
                                            .as_ref()
                                            .map(peer_from_input_peer),
                                        reply_from: None,
                                        reply_media: None,
                                        reply_to_top_id: i.top_msg_id,
                                        quote_text: i.quote_text,
                                        quote_entities: i.quote_entities,
                                        quote_offset: i.quote_offset,
                                        todo_item_id: None,
                                        poll_option: None,
                                        quote_rich: i.quote_rich,
                                    },
                                ))
                            }
                            tl::enums::InputReplyTo::Story(i) => {
                                Some(tl::enums::MessageReplyHeader::MessageReplyStoryHeader(
                                    tl::types::MessageReplyStoryHeader {
                                        peer: peer_from_input_peer(&i.peer),
                                        story_id: i.story_id,
                                    },
                                ))
                            }
                            tl::enums::InputReplyTo::MonoForum(_) => None,
                            tl::enums::InputReplyTo::EphemeralMessage(_) => None,
                        }),
                        date: update.date,
                        message: request.message,
                        media: update.media.map(|media| *media),
                        reply_markup: request.reply_markup,
                        entities: update.entities.or(request.entities),
                        views: None,
                        forwards: None,
                        replies: None,
                        edit_date: None,
                        post_author: None,
                        grouped_id: None,
                        reactions: None,
                        restriction_reason: None,
                        ttl_period: update.ttl_period,
                        quick_reply_shortcut_id: request.quick_reply_shortcut.and_then(
                            |q| match q {
                                tl::enums::InputQuickReplyShortcut::Shortcut(_) => None,
                                tl::enums::InputQuickReplyShortcut::Id(i) => Some(i.shortcut_id),
                            },
                        ),
                        effect: request.effect,
                        factcheck: None,
                        report_delivery_until_date: None,
                        paid_message_stars: None,
                        suggested_post: None,
                        schedule_repeat_period: None,
                        summary_from_language: None,
                        rich_message: None,
                    }
                    .into(),
                    pts: update.pts,
                    pts_count: update.pts_count,
                }
                .into(),
                date: update.date,
            }))
        }
        // Reuse a closely-related update type to keep pts consistent.
        UpdatesLike::AffectedMessages(affected) => Ok(update_short(tl::types::UpdateShort {
            update: tl::types::UpdateDeleteMessages {
                messages: Vec::new(),
                pts: affected.pts,
                pts_count: affected.pts_count,
            }
            .into(),
            date: 0,
        })),
        // Channel-specific variant: use UpdateDeleteChannelMessages so the pts is applied
        // to Key::Channel(channel_id) instead of Key::Common.
        UpdatesLike::AffectedChannelMessages {
            affected,
            channel_id,
            message_ids,
        } => Ok(update_short(tl::types::UpdateShort {
            update: tl::types::UpdateDeleteChannelMessages {
                channel_id,
                messages: message_ids,
                pts: affected.pts,
                pts_count: affected.pts_count,
            }
            .into(),
            date: 0,
        })),
        UpdatesLike::InvitedUsers(invited) => adapt_updates(invited.updates),
        UpdatesLike::ChatInviteJoinResult(result) => adapt_updates(result.updates),
        UpdatesLike::ConnectionClosed | UpdatesLike::MalformedUpdates => Err(Gap),
    }
}

pub(super) fn adapt_channel_difference(
    difference: tl::enums::updates::ChannelDifference,
) -> tl::types::updates::ChannelDifference {
    match difference {
        tl::enums::updates::ChannelDifference::Empty(difference) => {
            tl::types::updates::ChannelDifference {
                r#final: difference.r#final,
                pts: difference.pts,
                timeout: difference.timeout,
                new_messages: Vec::new(),
                other_updates: Vec::new(),
                chats: Vec::new(),
                users: Vec::new(),
                topics: None,
            }
        }
        tl::enums::updates::ChannelDifference::TooLong(difference) => {
            tl::types::updates::ChannelDifference {
                r#final: difference.r#final,
                pts: match difference.dialog {
                    tl::enums::Dialog::Dialog(d) => d
                        .pts
                        .expect("channelDifferenceTooLong dialog did not actually contain a pts"),
                    tl::enums::Dialog::Folder(_) => {
                        panic!("received a folder on channelDifferenceTooLong")
                    }
                    tl::enums::Dialog::Community(_) => {
                        panic!("received a community on channelDifferenceTooLong")
                    }
                },
                timeout: difference.timeout,
                new_messages: Vec::new(),
                other_updates: Vec::new(),
                chats: difference.chats,
                users: difference.users,
                topics: difference.topics,
            }
        }
        tl::enums::updates::ChannelDifference::Difference(difference) => difference,
    }
}

fn peer_from_input_peer(input_peer: &tl::enums::InputPeer) -> tl::enums::Peer {
    match input_peer {
        grammers_tl_types::enums::InputPeer::Empty => tl::types::PeerUser { user_id: 0 }.into(),
        grammers_tl_types::enums::InputPeer::PeerSelf => tl::types::PeerUser { user_id: 0 }.into(), // TODO can get self from client
        grammers_tl_types::enums::InputPeer::Chat(chat) => tl::types::PeerChat {
            chat_id: chat.chat_id,
        }
        .into(),
        grammers_tl_types::enums::InputPeer::User(user) => tl::types::PeerUser {
            user_id: user.user_id,
        }
        .into(),
        grammers_tl_types::enums::InputPeer::Channel(channel) => tl::types::PeerChannel {
            channel_id: channel.channel_id,
        }
        .into(),
        grammers_tl_types::enums::InputPeer::UserFromMessage(user) => tl::types::PeerUser {
            user_id: user.user_id,
        }
        .into(),
        grammers_tl_types::enums::InputPeer::ChannelFromMessage(channel) => {
            tl::types::PeerChannel {
                channel_id: channel.channel_id,
            }
            .into()
        }
    }
}

fn message_peer(message: &tl::enums::Message) -> Option<tl::enums::Peer> {
    match message {
        tl::enums::Message::Empty(m) => m.peer_id.clone(),
        tl::enums::Message::Message(m) => Some(m.peer_id.clone()),
        tl::enums::Message::Service(m) => Some(m.peer_id.clone()),
    }
}

fn message_channel_id(message: &tl::enums::Message) -> Option<i64> {
    match message {
        tl::enums::Message::Empty(m) => match &m.peer_id {
            Some(tl::enums::Peer::Channel(c)) => Some(c.channel_id),
            _ => None,
        },
        tl::enums::Message::Message(m) => match &m.peer_id {
            tl::enums::Peer::Channel(c) => Some(c.channel_id),
            _ => None,
        },
        tl::enums::Message::Service(m) => match &m.peer_id {
            tl::enums::Peer::Channel(c) => Some(c.channel_id),
            _ => None,
        },
    }
}

impl PtsInfo {
    pub(super) fn valid_update(update: &tl::enums::Update) -> bool {
        use tl::enums::Update::*;
        let valid_peer = match update {
            NewMessage(u) => !matches!(message_peer(&u.message), Some(tl::enums::Peer::Channel(_))),
            EditMessage(u) => {
                !matches!(message_peer(&u.message), Some(tl::enums::Peer::Channel(_)))
            }
            ReadHistoryInbox(u) => !matches!(u.peer, tl::enums::Peer::Channel(_)),
            ReadHistoryOutbox(u) => !matches!(u.peer, tl::enums::Peer::Channel(_)),
            PinnedMessages(u) => !matches!(u.peer, tl::enums::Peer::Channel(_)),
            MessageWidgetData(u) => !matches!(u.peer, tl::enums::Peer::Channel(_)),
            NewChannelMessage(u) => message_peer(&u.message)
                .is_none_or(|peer| matches!(peer, tl::enums::Peer::Channel(_))),
            EditChannelMessage(u) => message_peer(&u.message)
                .is_none_or(|peer| matches!(peer, tl::enums::Peer::Channel(_))),
            _ => true,
        };
        valid_peer
            && Self::raw_from_update(update).is_none_or(|info| {
                info.count >= 0
                    && (info.pts == NO_PTS || info.pts >= info.count)
                    && match info.key {
                        Key::Channel(id) => crate::types::PeerId::channel(id).is_some(),
                        _ => true,
                    }
            })
    }

    pub(super) fn from_update(update: &tl::enums::Update) -> Option<Self> {
        Self::raw_from_update(update).filter(|info| info.pts != NO_PTS)
    }

    fn raw_from_update(update: &tl::enums::Update) -> Option<Self> {
        use tl::enums::Update::*;
        match update {
            NewMessage(u) => Some(Self {
                key: Key::Common,
                pts: u.pts,
                count: u.pts_count,
            }),
            MessageId(_) => None,
            DeleteMessages(u) => Some(Self {
                key: Key::Common,
                pts: u.pts,
                count: u.pts_count,
            }),
            UserTyping(_) => None,
            ChatUserTyping(_) => None,
            ChatParticipants(_) => None,
            UserStatus(_) => None,
            UserName(_) => None,
            NewAuthorization(_) => None,
            NewEncryptedMessage(u) => Some(Self {
                key: Key::Secondary,
                pts: u.qts,
                count: 1,
            }),
            EncryptedChatTyping(_) => None,
            Encryption(_) => None,
            EncryptedMessagesRead(_) => None,
            ChatParticipantAdd(_) => None,
            ChatParticipantDelete(_) => None,
            DcOptions(_) => None,
            NotifySettings(_) => None,
            ServiceNotification(_) => None,
            Privacy(_) => None,
            UserPhone(_) => None,
            ReadHistoryInbox(u) => Some(Self {
                key: Key::Common,
                pts: u.pts,
                count: u.pts_count,
            }),
            ReadHistoryOutbox(u) => Some(Self {
                key: Key::Common,
                pts: u.pts,
                count: u.pts_count,
            }),
            WebPage(u) => Some(Self {
                key: Key::Common,
                pts: u.pts,
                count: u.pts_count,
            }),
            ReadMessagesContents(u) => Some(Self {
                key: Key::Common,
                pts: u.pts,
                count: u.pts_count,
            }),
            ChannelTooLong(u) => u.pts.map(|pts| Self {
                key: Key::Channel(u.channel_id),
                pts,
                count: 0,
            }),
            Channel(_) => None,
            // Telegram actually sends `updateNewChannelMessage(messageEmpty(…))`, and because
            // there's no way to tell which channel ID this `pts` belongs to, the best we can
            // do is ignore it.
            //
            // Future messages should trigger a gap that we need to recover from.
            NewChannelMessage(u) => message_channel_id(&u.message).map(|channel_id| Self {
                key: Key::Channel(channel_id),
                pts: u.pts,
                count: u.pts_count,
            }),
            ReadChannelInbox(u) => Some(Self {
                key: Key::Channel(u.channel_id),
                pts: u.pts,
                count: 0,
            }),
            DeleteChannelMessages(u) => Some(Self {
                key: Key::Channel(u.channel_id),
                pts: u.pts,
                count: u.pts_count,
            }),
            ChannelMessageViews(_) => None,
            ChatParticipantAdmin(_) => None,
            NewStickerSet(_) => None,
            StickerSetsOrder(_) => None,
            StickerSets(_) => None,
            SavedGifs => None,
            BotInlineQuery(_) => None,
            BotInlineSend(_) => None,
            EditChannelMessage(u) => message_channel_id(&u.message).map(|channel_id| Self {
                key: Key::Channel(channel_id),
                pts: u.pts,
                count: u.pts_count,
            }),
            BotCallbackQuery(_) => None,
            EditMessage(u) => Some(Self {
                key: Key::Common,
                pts: u.pts,
                count: u.pts_count,
            }),
            InlineBotCallbackQuery(_) => None,
            ReadChannelOutbox(_) => None,
            DraftMessage(_) => None,
            ReadFeaturedStickers => None,
            RecentStickers => None,
            Config => None,
            PtsChanged => None,
            ChannelWebPage(u) => Some(Self {
                key: Key::Channel(u.channel_id),
                pts: u.pts,
                count: u.pts_count,
            }),
            DialogPinned(_) => None,
            PinnedDialogs(_) => None,
            BotWebhookJson(_) => None,
            BotWebhookJsonquery(_) => None,
            BotShippingQuery(_) => None,
            BotPrecheckoutQuery(_) => None,
            PhoneCall(_) => None,
            LangPackTooLong(_) => None,
            LangPack(_) => None,
            FavedStickers => None,
            ChannelReadMessagesContents(_) => None,
            ContactsReset => None,
            ChannelAvailableMessages(_) => None,
            DialogUnreadMark(_) => None,
            MessagePoll(_) => None,
            ChatDefaultBannedRights(_) => None,
            FolderPeers(u) => Some(Self {
                key: Key::Common,
                pts: u.pts,
                count: u.pts_count,
            }),
            PeerSettings(_) => None,
            PeerLocated(_) => None,
            NewScheduledMessage(_) => None,
            DeleteScheduledMessages(_) => None,
            Theme(_) => None,
            GeoLiveViewed(_) => None,
            LoginToken => None,
            MessagePollVote(u) => Some(Self {
                key: Key::Secondary,
                pts: u.qts,
                count: 1,
            }),
            DialogFilter(_) => None,
            DialogFilterOrder(_) => None,
            DialogFilters => None,
            PhoneCallSignalingData(_) => None,
            ChannelMessageForwards(_) => None,
            ReadChannelDiscussionInbox(_) => None,
            ReadChannelDiscussionOutbox(_) => None,
            PeerBlocked(_) => None,
            ChannelUserTyping(_) => None,
            PinnedMessages(u) => Some(Self {
                key: Key::Common,
                pts: u.pts,
                count: u.pts_count,
            }),
            PinnedChannelMessages(u) => Some(Self {
                key: Key::Channel(u.channel_id),
                pts: u.pts,
                count: u.pts_count,
            }),
            Chat(_) => None,
            GroupCallParticipants(_) => None,
            GroupCall(_) => None,
            PeerHistoryTtl(_) => None,
            ChatParticipant(u) => Some(Self {
                key: Key::Secondary,
                pts: u.qts,
                count: 1,
            }),
            ChannelParticipant(u) => Some(Self {
                key: Key::Secondary,
                pts: u.qts,
                count: 1,
            }),
            BotStopped(u) => Some(Self {
                key: Key::Secondary,
                pts: u.qts,
                count: 1,
            }),
            GroupCallConnection(_) => None,
            BotCommands(_) => None,
            PendingJoinRequests(_) => None,
            BotChatInviteRequester(u) => Some(Self {
                key: Key::Secondary,
                pts: u.qts,
                count: 1,
            }),
            MessageReactions(_) => None,
            AttachMenuBots => None,
            WebViewResultSent(_) => None,
            BotMenuButton(_) => None,
            SavedRingtones => None,
            TranscribedAudio(_) => None,
            ReadFeaturedEmojiStickers => None,
            UserEmojiStatus(_) => None,
            RecentEmojiStatuses => None,
            RecentReactions => None,
            MoveStickerSetToTop(_) => None,
            MessageExtendedMedia(_) => None,
            User(_) => None,
            AutoSaveSettings => None,
            Story(_) => None,
            NewStoryReaction(_) => None,
            ReadStories(_) => None,
            StoryId(_) => None,
            StoriesStealthMode(_) => None,
            SentStoryReaction(_) => None,
            BotChatBoost(u) => Some(Self {
                key: Key::Secondary,
                pts: u.qts,
                count: 1,
            }),
            ChannelViewForumAsMessages(_) => None,
            PeerWallpaper(_) => None,
            BotMessageReaction(u) => Some(Self {
                key: Key::Secondary,
                pts: u.qts,
                count: 1,
            }),
            BotMessageReactions(u) => Some(Self {
                key: Key::Secondary,
                pts: u.qts,
                count: 1,
            }),
            SavedDialogPinned(_) => None,
            PinnedSavedDialogs(_) => None,
            SavedReactionTags => None,
            SmsJob(_) => None,
            QuickReplies(_) => None,
            NewQuickReply(_) => None,
            DeleteQuickReply(_) => None,
            QuickReplyMessage(_) => None,
            DeleteQuickReplyMessages(_) => None,
            BotBusinessConnect(u) => Some(Self {
                key: Key::Secondary,
                pts: u.qts,
                count: 1,
            }),
            BotNewBusinessMessage(u) => Some(Self {
                key: Key::Secondary,
                pts: u.qts,
                count: 1,
            }),
            BotEditBusinessMessage(u) => Some(Self {
                key: Key::Secondary,
                pts: u.qts,
                count: 1,
            }),
            // One event however many messages it names: `qts` events are never grouped.
            BotDeleteBusinessMessage(u) => Some(Self {
                key: Key::Secondary,
                pts: u.qts,
                count: 1,
            }),
            StarsBalance(_) => None,
            BusinessBotCallbackQuery(_) => None,
            StarsRevenueStatus(_) => None,
            BotPurchasedPaidMedia(u) => Some(Self {
                key: Key::Secondary,
                pts: u.qts,
                count: 1,
            }),
            PaidReactionPrivacy(_) => None,
            SentPhoneCode(_) => None,
            GroupCallChainBlocks(_) => None,
            ReadMonoForumInbox(_) => None,
            ReadMonoForumOutbox(_) => None,
            MonoForumNoPaidException(_) => None,
            GroupCallMessage(_) => None,
            GroupCallEncryptedMessage(_) => None,
            PinnedForumTopic(_) => None,
            PinnedForumTopics(_) => None,
            DeleteGroupCallMessages(_) => None,
            StarGiftAuctionState(_) => None,
            StarGiftAuctionUserState(_) => None,
            EmojiGameInfo(_) => None,
            StarGiftCraftFail => None,
            ChatParticipantRank(_) => None,
            ManagedBot(u) => Some(Self {
                key: Key::Secondary,
                pts: u.qts,
                count: 1,
            }),
            BotGuestChatQuery(u) => Some(Self {
                key: Key::Secondary,
                pts: u.qts,
                count: 1,
            }),
            AiComposeTones => None,
            JoinChatWebViewDecision(_) => None,
            NewBotConnection(_) => None,
            WebBrowserSettings(_) => None,
            WebBrowserException(_) => None,
            NewEphemeralMessage(_) => None,
            DeleteEphemeralMessages(_) => None,
            EditEphemeralMessage(_) => None,
            EphemeralBotCallbackQuery(_) => None,
            BotStarsSubscription(u) => Some(Self {
                key: Key::Secondary,
                pts: u.qts,
                count: 1,
            }),
            WalletState(_) => None,
            SentWalletTransaction(_) => None,
            WalletGaslessInfo(_) => None,
            WalletTonConnectSession(_) => None,
            WalletTonConnectPendingDisconnect(_) => None,
            // Layer 233. These five carry neither `pts` nor `qts`.
            EditForumTopic(_) => None,
            BotWidgetQuery(_) => None,
            InlineBotWidgetQuery(_) => None,
            BotWidgetCopyQuery(_) => None,
            TranscribedAudioFile(_) => None,
            // The common sequence, like `updatePinnedMessages`: TDLib (`is_pts_update`),
            // Telegram Desktop (`updateAndApply`) and Telegram for Android (`getUpdateType`
            // 0) all apply it there, and the schema has no channel form of it. A channel
            // `peer` is rejected by `valid_update`, as TDLib's `check_pts_update` does.
            MessageWidgetData(u) => Some(Self {
                key: Key::Common,
                pts: u.pts,
                count: u.pts_count,
            }),
            // No wildcard: an update a new layer adds must be given its sequence here to
            // compile. One with `pts` or `qts` that falls through as `None` is delivered,
            // and the next update of its sequence then looks like a gap.
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use grammers_tl_types::{Deserializable, Identifiable, Serializable};

    fn contact() -> tl::enums::MessageMedia {
        tl::types::MessageMediaContact {
            phone_number: "123".into(),
            first_name: "first".into(),
            last_name: "last".into(),
            vcard: "card".into(),
            user_id: 7,
        }
        .into()
    }

    /// A forwarded reply, as the server sends it to a private chat or to a basic group.
    fn short_message(chat: bool) -> tl::enums::Updates {
        let mut bytes = Vec::new();
        if chat {
            tl::types::UpdateShortChatMessage::CONSTRUCTOR_ID.serialize(&mut bytes);
        } else {
            tl::types::UpdateShortMessage::CONSTRUCTOR_ID.serialize(&mut bytes);
        }
        ((1u32 << 2) | (1 << 3)).serialize(&mut bytes);
        5i32.serialize(&mut bytes);
        6i64.serialize(&mut bytes);
        if chat {
            7i64.serialize(&mut bytes);
        }
        b"short text".as_slice().serialize(&mut bytes);
        8i32.serialize(&mut bytes);
        1i32.serialize(&mut bytes);
        9i32.serialize(&mut bytes);
        tl::types::MessageFwdHeader::CONSTRUCTOR_ID.serialize(&mut bytes);
        (1u32 << 5).serialize(&mut bytes);
        b"forwarder".as_slice().serialize(&mut bytes);
        77i32.serialize(&mut bytes);
        tl::types::MessageReplyHeader::CONSTRUCTOR_ID.serialize(&mut bytes);
        (1u32 << 4).serialize(&mut bytes);
        41i32.serialize(&mut bytes);
        tl::enums::Updates::from_bytes(&bytes).unwrap()
    }

    fn only_message(combined: tl::types::UpdatesCombined) -> tl::types::Message {
        let [tl::enums::Update::NewMessage(update)] =
            <[_; 1]>::try_from(combined.updates).unwrap_or_else(|updates| panic!("{updates:?}"))
        else {
            panic!("expected one new message");
        };
        match update.message {
            tl::enums::Message::Message(message) => *message,
            other => panic!("{other:?}"),
        }
    }

    /// The short updates hold their headers in a `Box`, a message holds them inline: the
    /// message made from one must end up with the same headers.
    #[test]
    fn a_short_message_hands_its_boxed_headers_to_the_message() {
        for chat in [false, true] {
            let message = only_message(adapt(UpdatesLike::Updates(short_message(chat))).unwrap());
            assert_eq!((message.id, message.message.as_str()), (5, "short text"));
            match message.fwd_from {
                Some(tl::enums::MessageFwdHeader::Header(header)) => {
                    assert_eq!(header.from_name.as_deref(), Some("forwarder"));
                    assert_eq!(header.date, 77);
                }
                None => panic!("the forward header was lost"),
            }
            match message.reply_to {
                Some(tl::enums::MessageReplyHeader::Header(header)) => {
                    assert_eq!(header.reply_to_msg_id, Some(41));
                }
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn a_short_sent_message_hands_its_boxed_media_to_the_message() {
        for media in [None, Some(contact())] {
            let request = tl::functions::messages::SendMessage {
                no_webpage: false,
                silent: false,
                background: false,
                clear_draft: false,
                peer: tl::types::InputPeerUser {
                    user_id: 6,
                    access_hash: 1,
                }
                .into(),
                reply_to: None,
                message: "sent text".into(),
                random_id: 9,
                reply_markup: None,
                entities: None,
                schedule_date: None,
                schedule_repeat_period: None,
                send_as: None,
                noforwards: false,
                update_stickersets_order: false,
                invert_media: false,
                quick_reply_shortcut: None,
                effect: None,
                allow_paid_floodskip: false,
                allow_paid_stars: None,
                suggested_post: None,
                rich_message: None,
            };
            let update = tl::types::UpdateShortSentMessage {
                out: true,
                id: 5,
                pts: 8,
                pts_count: 1,
                date: 9,
                media: media.clone().map(Box::new),
                entities: None,
                ttl_period: None,
            };
            let message = only_message(
                adapt(UpdatesLike::ShortSentMessage {
                    request: Box::new(request),
                    update,
                })
                .unwrap(),
            );
            assert_eq!((message.id, message.message.as_str()), (5, "sent text"));
            assert_eq!(message.media, media);
        }
    }
}
