-- Friends see when you are in ghost mode, instead of a plain "not on campus".
--
-- friends_presence() gains a `ghost` column (true while the friend's sharing is
-- off). Nothing new is revealed: friends could already read profiles.sharing
-- through the "self or friend" policy. The zone itself stays hidden in ghost
-- mode, as before.
--
-- The return type changes, so the function is dropped and created again;
-- older apps ignore the extra column.

drop function public.friends_presence();

create function public.friends_presence()
returns table (
  friend_id    uuid,
  display_name text,
  avatar_url   text,
  zone_id      text,
  updated_at   timestamptz,
  ghost        boolean
)
language sql stable security definer set search_path = '' as $$
  select p.id, p.display_name, p.avatar_url,
         case when p.sharing and pr.updated_at > now() - interval '30 minutes' then pr.zone_id end,
         case when p.sharing and pr.updated_at > now() - interval '30 minutes' then pr.updated_at end,
         not p.sharing
    from public.friendships f
    join public.profiles p on p.id = f.friend_id
    left join public.presence pr on pr.user_id = f.friend_id
   where f.user_id = public.require_uid()
   order by p.display_name
$$;

revoke execute on function public.friends_presence() from public, anon;
grant execute on function public.friends_presence() to authenticated;
