-- Sửa số migration của CSDL đã chạy nhánh dev cũ của Azure DevOps (QUESTIONS.md 212 (a)).
--
-- Nhánh dev cũ đánh số 0023_upcoming_apps … 0026_repo_links (và có thể cả 0027–0031 nếu đã gộp main theo
-- số cũ); main giữ 0023–0027 và chuyển các migration đó thành 0028–0031. Nội dung SQL không đổi, nên chỉ cần
-- đổi số trong _sqlx_migrations. Script nhận diện từng dòng theo tên (description), đổi sang số mới, rồi
-- kiểm checksum với tệp trong services/feco-server/migrations; lệch bất kỳ chỗ nào thì hủy toàn bộ.
-- Migration của main chưa chạy (23–27) sẽ được máy chủ chạy ở lần khởi động sau. Chạy lại khi đã đúng
-- số thì không đổi gì.
--
--   docker compose exec -T postgres psql -U vietsoft -d vietsoft -v ON_ERROR_STOP=1 < deploy/fix-migration-numbers.sql

BEGIN;

CREATE TEMP TABLE expected (version bigint PRIMARY KEY, description text UNIQUE, checksum text) ON COMMIT DROP;
INSERT INTO expected VALUES
  (23, 'vnd prices and licenses', '0831661af0da8683fd22cae62742db5f4d940896a454ef4246277f536a47f1928f0045e0505e6cffa9893aa380054a4c'),
  (24, 'integration proposals',   '35cdee9733e0f7c92607aa0f53b0c756df1a5e04f2f7a4dfb41a7973b659f4fc7920b4cf520a76f441e4e7f01f01675c'),
  (25, 'payment review fixes',    'c4836e64753c7fff9e655413195a33fabc8beffd675e55c3c07c82455415ba846b841cf77c94522b151ae07c977654b4'),
  (26, 'local ai',                '0f110af05eae61014d38d635a038342be81d077a0e4f5919d82ff4984237eea024ae026d7bac8daf8b7989d0d50aa56c'),
  (27, 'ai preference',           '047b14979658610654f7e7f6b26a035944a69b31a02c21410ebfc164c905cef78bad23a82663ffe5890c41c9b86a2d2e'),
  (28, 'upcoming apps',           'd6c00da2fa671b8f3650641afdc82ffd98f2de8dd23bfe2a1b18e28552f980b46d5f20138426fab088546c6d6c128413'),
  (29, 'upcoming screenshots',    'ea236d72b6e051d637d4c533734baeb4cbeae0edaee5c3c764a8c7173dc6118ee7b02e8680d249e3a50bff51a4d9be86'),
  (30, 'tuf jobs',                'df86ece937cc8a4d714e02ac8fc6385f0c3b5b22d06f069cf98d93c195e15d9da3b63742356bfc3814e3ea7e2687981b'),
  (31, 'repo links',              'b983646baab7aa8c7ce090009410c36ba0add68ee95713d7d6e768288a885c73d6767d57c69ef401f1fd81d7ea730fac');

DO $$
DECLARE
  bad text;
BEGIN
  -- Mọi dòng từ 23 trở đi phải là một migration đã biết, đúng nội dung.
  SELECT string_agg(format('%s "%s"', m.version, m.description), ', ') INTO bad
  FROM _sqlx_migrations m LEFT JOIN expected e ON e.description = m.description
  WHERE m.version >= 23 AND (e.description IS NULL OR encode(m.checksum, 'hex') <> e.checksum);
  IF bad IS NOT NULL THEN
    RAISE EXCEPTION 'Migration lạ hoặc khác nội dung, không sửa gì: %', bad;
  END IF;
  SELECT string_agg(format('%s "%s"', version, description), ', ') INTO bad
  FROM _sqlx_migrations WHERE NOT success;
  IF bad IS NOT NULL THEN
    RAISE EXCEPTION 'Có migration chạy dở, không sửa gì: %', bad;
  END IF;
END $$;

CREATE TABLE IF NOT EXISTS _sqlx_migrations_before_renumber AS TABLE _sqlx_migrations;

-- Đổi qua số âm trước để không đụng khóa chính khi hai số đổi chéo nhau.
UPDATE _sqlx_migrations m SET version = -e.version
FROM expected e WHERE m.description = e.description AND m.version <> e.version;
UPDATE _sqlx_migrations SET version = -version WHERE version < 0;

DO $$
DECLARE
  bad text;
BEGIN
  SELECT string_agg(format('%s "%s"', m.version, m.description), ', ') INTO bad
  FROM _sqlx_migrations m JOIN expected e ON e.description = m.description
  WHERE m.version <> e.version OR encode(m.checksum, 'hex') <> e.checksum;
  IF bad IS NOT NULL THEN
    RAISE EXCEPTION 'Kiểm sau khi đổi số không khớp: %', bad;
  END IF;
END $$;

SELECT version, description FROM _sqlx_migrations WHERE version >= 23 ORDER BY version;

COMMIT;
