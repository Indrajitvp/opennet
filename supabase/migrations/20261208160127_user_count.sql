-- How many students have signed in to opennet so far (About → tap the version
-- twice). Every Google sign-in gets one row in public.profiles (handle_new_user
-- trigger), so this is a plain count. Only the number leaves the database:
-- profiles stays unreadable to anon, hence SECURITY DEFINER.
create function public.user_count() returns bigint
language sql stable security definer set search_path = '' as $$
  select count(*) from public.profiles
$$;

revoke execute on function public.user_count() from public;
grant execute on function public.user_count() to anon, authenticated;
