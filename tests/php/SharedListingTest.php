<?php

use Illuminate\Http\Request;
use Tests\Models\Post;
use Tests\Models\Tag;
use function Spatie\PestPluginTestTime\testTime;

it('matches the cross-language listing fixture', function () {
    $fixture = json_decode(file_get_contents(getenv('LMF_SHARED_FIXTURE')), true, flags: JSON_THROW_ON_ERROR);
    Post::query()->insert($fixture['posts']);
    foreach ($fixture['cases'] as $case) {
        app()->instance('request', Request::create('/?' . $case['query']));
        expect(Post::query()
            ->filterByQueryString()
            ->searchByQueryString()
            ->sortByQueryString()
            ->orderBy('posts.id')
            ->pluck('posts.id')
            ->all())->toBe($case['ids'], $case['query']);
    }
});

it('matches the cross-language timeframe fixture', function () {
    $fixture = json_decode(file_get_contents(getenv('LMF_TIMEFRAME_FIXTURE')), true, flags: JSON_THROW_ON_ERROR);
    testTime()->freeze($fixture['now'], DATE_RFC3339);
    $tag = Tag::factory()->create(['title' => 'Primary']);
    $other = Tag::factory()->create(['title' => 'Other']);
    foreach ($fixture['ranges'] as [$start, $end]) {
        Post::factory()->hasAttached($tag, [
            'start' => $start === null ? null : $start.' 00:00:00',
            'end' => $end === null ? null : $end.' 00:00:00',
        ])->create();
    }
    Post::factory()->hasAttached($other)->create();
    Post::factory()->create();
    $names = ['day' => 'tag_timeframe_filter_day', 'month' => 'tag_timeframe_filter', 'year' => 'tag_timeframe_filter_year'];
    foreach ($fixture['cases'] as [$wire, $count]) {
        parse_str($wire, $parsed);
        $precision = array_key_first($parsed);
        if (isset($parsed[$precision]['values'])) {
            expect($parsed[$precision]['values'])->toBe('1');
            $parsed[$precision]['values'] = $tag->getKey();
        }
        expect(Post::filter([$names[$precision] => $parsed[$precision]])->count())->toBe($count, $wire);
    }
});
